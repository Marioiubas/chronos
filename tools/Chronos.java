import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileVisitResult;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.jar.Attributes;
import java.util.jar.JarEntry;
import java.util.jar.JarOutputStream;
import java.util.jar.Manifest;
import java.util.regex.Pattern;
import javax.tools.ToolProvider;

/** JDK-only build, verification, and documentation utility. Run from the repo root. */
public final class Chronos {
    private static final Path ROOT = Path.of("").toAbsolutePath().normalize();
    private static final Path BUILD = ROOT.resolve("build");
    private static final Path MAIN = BUILD.resolve("classes/main");
    private static final Path TEST = BUILD.resolve("classes/test");
    private static final Path JAR = BUILD.resolve("chronos.jar");
    private static final Path FIXTURES = ROOT.resolve("src/test/fixtures");
    private static final String APP = "chronos.app.ChronosApplication";
    private static final Set<String> EXCLUDED = Set.of(".git", "build", ".tooling", ".local");
    /** Deterministic packages and the chronos packages each must not reference. */
    private static final Map<String, String> DETERMINISTIC_PACKAGES = Map.of(
            "core", "simulation|network|consensus|experiment|visualization|chart|ui|app",
            "simulation", "network|consensus|experiment|visualization|chart|ui|app",
            "network", "consensus|experiment|visualization|chart|ui|app",
            "consensus", "experiment|visualization|chart|ui|app",
            "experiment", "visualization|chart|ui|app",
            "visualization", "chart|ui|app");
    /** UI, sockets, I/O, wall time, concurrency, randomness, and hash-ordered collections. */
    private static final Pattern NONDETERMINISTIC = Pattern.compile(
            "java\\.awt|javax\\.swing|java\\.net|java\\.io|java\\.nio|java\\.time|java\\.util\\.concurrent"
            + "|\\b(Random|SecureRandom|ThreadLocalRandom|Thread|HashMap|HashSet|IdentityHashMap)\\b"
            + "|currentTimeMillis|nanoTime|parallelStream|System\\.(in|out|err)\\b");
    /**
     * Packages that may use Swing/AWT, and the chronos packages each must not reference:
     * the Swing shell sees only core values and the visualization read model (ADR-0010);
     * the chart package sees no other chronos package at all (ADR-0011).
     */
    private static final Map<String, String> AWT_PACKAGES = Map.of(
            "ui", "simulation|network|consensus|experiment|chart|app",
            "chart", "core|simulation|network|consensus|experiment|visualization|ui|app");
    /** Swing/AWT is allowed there; threads, I/O, wall time, randomness, and hash order are not. */
    private static final Pattern AWT_FORBIDDEN = Pattern.compile(
            "java\\.net|java\\.io|java\\.nio|java\\.time|java\\.util\\.concurrent|javax\\.imageio"
            + "|\\b(Random|SecureRandom|ThreadLocalRandom|Thread|SwingWorker|HashMap|HashSet|IdentityHashMap)\\b"
            + "|currentTimeMillis|nanoTime|parallelStream|System\\.(in|out|err)\\b");

    private Chronos() {}

    public static void main(String[] args) {
        try {
            if (!Files.isDirectory(ROOT.resolve("src/main/java"))) {
                throw new IllegalStateException("Run this command from the Chronos repository root");
            }
            if (Runtime.version().feature() < 25) {
                throw new IllegalStateException("Chronos requires JDK 25 or newer (targets Java 25)");
            }
            String task = args.length == 0 ? "verify" : args[0];
            if (args.length > 1) {
                throw new IllegalArgumentException("Expected one task name");
            }
            switch (task) {
                case "build" -> build();
                case "test" -> { compileMain(); test(); }
                case "run" -> { build(); System.out.print(runJava(List.of("-jar", JAR.toString()))); }
                case "check-architecture" -> checkArchitecture();
                case "check-docs" -> checkDocs();
                case "clean" -> deleteTree(BUILD);
                case "verify" -> {
                    deleteTree(BUILD);
                    build();
                    test();
                    checkArchitecture();
                    checkDocs();
                    verifyDemos();
                    System.out.println("PASS: complete JDK-only verification");
                }
                default -> throw new IllegalArgumentException(
                        "Tasks: verify, build, test, run, check-architecture, check-docs, clean");
            }
        } catch (Exception failure) {
            System.err.println("ERROR: " + failure.getMessage());
            System.exit(1);
        }
    }

    private static void build() throws IOException {
        compileMain();
        var manifest = new Manifest();
        manifest.getMainAttributes().put(Attributes.Name.MANIFEST_VERSION, "1.0");
        manifest.getMainAttributes().put(Attributes.Name.MAIN_CLASS, APP);
        manifest.getMainAttributes().put(Attributes.Name.IMPLEMENTATION_VERSION, "1.0.0-SNAPSHOT");
        String revision = revision();
        String digest = sourceDigest();
        manifest.getMainAttributes().putValue("Chronos-Revision", revision);
        manifest.getMainAttributes().putValue("Chronos-Source-Digest", digest);
        try (var jar = new JarOutputStream(Files.newOutputStream(JAR))) {
            var header = new JarEntry("META-INF/MANIFEST.MF");
            header.setTime(0L);
            jar.putNextEntry(header);
            manifest.write(jar);
            jar.closeEntry();
            for (Path file : filesUnder(MAIN, ".class")) {
                var entry = new JarEntry(MAIN.relativize(file).toString().replace('\\', '/'));
                entry.setTime(0L);
                jar.putNextEntry(entry);
                Files.copy(file, jar);
                jar.closeEntry();
            }
        }
        System.out.println("Built build/chronos.jar (revision " + revision + ", sources " + digest + ")");
    }

    /**
     * The commit checked out, read from {@code .git} files without running git (ADR-0011):
     * a branch ref (loose or packed), a detached head, or a linked worktree. Returns
     * {@code unknown} when there is no readable repository. It cannot see uncommitted
     * changes; {@link #sourceDigest()} identifies the sources themselves.
     */
    static String revision() {
        return revision(ROOT.resolve(".git"));
    }

    static String revision(Path dotGit) {
        try {
            Path gitDir = dotGit;
            if (Files.isRegularFile(dotGit)) {
                String pointer = Files.readString(dotGit, StandardCharsets.UTF_8).trim();
                if (!pointer.startsWith("gitdir: ")) {
                    return "unknown";
                }
                gitDir = dotGit.getParent().resolve(pointer.substring("gitdir: ".length())).normalize();
            }
            if (!Files.isRegularFile(gitDir.resolve("HEAD"))) {
                return "unknown";
            }
            String head = Files.readString(gitDir.resolve("HEAD"), StandardCharsets.UTF_8).trim();
            if (!head.startsWith("ref: ")) {
                return head.matches("[0-9a-f]{40}") ? head : "unknown";
            }
            String ref = head.substring("ref: ".length());
            Path common = gitDir;
            if (Files.isRegularFile(gitDir.resolve("commondir"))) {
                common = gitDir.resolve(Files.readString(gitDir.resolve("commondir"), StandardCharsets.UTF_8).trim())
                        .normalize();
            }
            for (Path base : List.of(gitDir, common)) {
                Path loose = base.resolve(ref);
                if (Files.isRegularFile(loose)) {
                    return Files.readString(loose, StandardCharsets.UTF_8).trim();
                }
            }
            Path packed = common.resolve("packed-refs");
            if (Files.isRegularFile(packed)) {
                for (String line : Files.readAllLines(packed, StandardCharsets.UTF_8)) {
                    if (line.endsWith(" " + ref)) {
                        return line.substring(0, line.indexOf(' '));
                    }
                }
            }
            return "unknown";
        } catch (IOException unreadable) {
            return "unknown";
        }
    }

    /** SHA-256 over every main source file: its path relative to the root, then its bytes. */
    static String sourceDigest() throws IOException {
        try {
            var sha = java.security.MessageDigest.getInstance("SHA-256");
            for (Path file : filesUnder(ROOT.resolve("src/main/java"), ".java")) {
                sha.update(ROOT.relativize(file).toString().replace('\\', '/').getBytes(StandardCharsets.UTF_8));
                sha.update((byte) 0);
                sha.update(Files.readAllBytes(file));
                sha.update((byte) 0);
            }
            return java.util.HexFormat.of().formatHex(sha.digest());
        } catch (java.security.NoSuchAlgorithmException impossible) {
            throw new IllegalStateException("Every JDK provides SHA-256", impossible);
        }
    }

    private static void compileMain() throws IOException {
        compile(ROOT.resolve("src/main/java"), MAIN, null);
    }

    private static void compile(Path source, Path output, Path classpath) throws IOException {
        var compiler = ToolProvider.getSystemJavaCompiler();
        if (compiler == null) {
            throw new IllegalStateException("A full JDK is required; javac is unavailable");
        }
        deleteTree(output);
        Files.createDirectories(output);
        var arguments = new ArrayList<>(List.of("--release", "25", "-encoding", "UTF-8",
                "-Xlint:all", "-Werror", "-d", output.toString()));
        if (classpath != null) {
            arguments.addAll(List.of("-classpath", classpath.toString()));
        }
        List<Path> sources = filesUnder(source, ".java");
        if (sources.isEmpty()) {
            throw new IllegalStateException("No Java sources in " + source);
        }
        sources.forEach(file -> arguments.add(file.toString()));
        if (compiler.run(null, System.out, System.err, arguments.toArray(String[]::new)) != 0) {
            throw new IllegalStateException("Compilation failed for " + ROOT.relativize(source));
        }
    }

    private static void test() throws IOException, InterruptedException {
        compile(ROOT.resolve("src/test/java"), TEST, MAIN);
        String classpath = MAIN + java.io.File.pathSeparator + TEST;
        String output = runJava(List.of("-cp", classpath, "chronos.testing.TestRunner"));
        Files.writeString(BUILD.resolve("test-results.txt"), output, StandardCharsets.UTF_8);
        System.out.print(output);
    }

    private static void verifyDemos() throws IOException, InterruptedException {
        verifyDemo(List.of(), "flood-once.trace", "demo-trace.txt");
        verifyDemo(List.of("flood", "seed=42", "jitter=3", "loss=150"), "flood-seeded.trace", "seeded-trace.txt");
        verifyDemo(List.of("raft"), "raft.trace", "raft-trace.txt");
        verifyDemo(List.of("replicate"), "replicate.trace", "replicate-trace.txt");
        verifyDemo(List.of("partition", "minority-leader"), "partition-minority-leader.trace",
                "partition-minority-leader-trace.txt");
        verifyDemo(List.of("partition", "majority-leader"), "partition-majority-leader.trace",
                "partition-majority-leader-trace.txt");
        verifyDemo(List.of("partition", "majority-leader", "prevote=on"), "partition-majority-leader-prevote.trace",
                "partition-majority-leader-prevote-trace.txt");
        verifyDemo(List.of("stale-leader", "prevote=on", "checkquorum=on"), "stale-leader-prevote-checkquorum.trace",
                "stale-leader-prevote-checkquorum-trace.txt");
        verifyDemo(List.of("script", "src/test/fixtures/lab-session.script"), "lab-session.trace",
                "lab-session-trace.txt");
        verifyDemo(List.of("script", "src/test/fixtures/lab-clients.script"), "lab-clients.trace", "lab-clients-trace.txt");
        verifyDemo(List.of("script", "src/test/fixtures/lab-membership.script"), "lab-membership.trace",
                "lab-membership-trace.txt");
        verifyDemo(List.of("ordering"), "ordering.trace", "ordering-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-smoke.plan"), "experiment-smoke.csv",
                "experiment-smoke.csv");
        verifyDemo(List.of("timeline", "src/test/fixtures/experiment-smoke.plan"), "experiment-smoke-timeline.csv",
                "experiment-smoke-timeline.csv");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-clusters.plan"), "experiment-clusters.csv",
                "experiment-clusters.csv");
        for (String mode : List.of("at-most-once", "at-least-once", "exactly-once")) {
            verifyDemo(List.of("client", mode), "client-" + mode + ".trace", "client-" + mode + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-clients.plan"), "experiment-clients.csv",
                "experiment-clients.csv");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-latency.plan"), "experiment-latency.csv",
                "experiment-latency.csv");
        for (String mode : List.of("local", "read-index")) {
            verifyDemo(List.of("stale-read", mode), "stale-read-" + mode + ".trace", "stale-read-" + mode + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-reads.plan"), "experiment-reads.csv",
                "experiment-reads.csv");
        for (String variant : List.of("transfer", "lost-target")) {
            verifyDemo(List.of("handover", variant), "handover-" + variant + ".trace", "handover-" + variant + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-transfers.plan"), "experiment-transfers.csv",
                "experiment-transfers.csv");
        for (String variant : List.of("auto", "down-auto")) {
            verifyDemo(List.of("handover", variant), "handover-" + variant + ".trace", "handover-" + variant + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-auto-transfers.plan"), "experiment-auto-transfers.csv",
                "experiment-auto-transfers.csv");
        verifyDemo(List.of("script", "src/test/fixtures/lab-auto-transfer.script"), "lab-auto-transfer.trace",
                "lab-auto-transfer-trace.txt");
        verifyDemo(List.of("catch-up"), "catch-up.trace", "catch-up-trace.txt");
        verifyDemo(List.of("catch-up", "snapshot=8"), "catch-up-snapshot8.trace", "catch-up-snapshot8-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-snapshots.plan"), "experiment-snapshots.csv",
                "experiment-snapshots.csv");
        // ADR-0034: AppendEntries anchored at the snapshot, a wide state sent in chunks over a bandwidth, and a plan.
        verifyDemo(List.of("catch-up", "snapshot=4", "anchor=on"), "catch-up-snapshot4-anchor.trace",
                "catch-up-snapshot4-anchor-trace.txt");
        verifyDemo(List.of("catch-up", "wide=on", "snapshot=8", "chunk=4", "bandwidth=2"),
                "catch-up-wide-snapshot8-chunk4-bandwidth2.trace", "catch-up-wide-snapshot8-chunk4-bandwidth2-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-sizes.plan"), "experiment-sizes.csv",
                "experiment-sizes.csv");
        for (String variant : List.of("add", "remove", "remove-leader")) {
            verifyDemo(List.of("membership", variant), "membership-" + variant + ".trace", "membership-" + variant + "-trace.txt");
        }
        verifyDemo(List.of("membership", "remove", "leasevote=on"), "membership-remove-leasevote.trace",
                "membership-remove-leasevote-trace.txt");
        // ADR-0032: a spare caught up ahead, two members replaced step by step and in one joint change, and a plan.
        for (String variant : List.of("add-ahead", "replace", "replace-joint")) {
            verifyDemo(List.of("membership", variant), "membership-" + variant + ".trace", "membership-" + variant + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-joint.plan"), "experiment-joint.csv",
                "experiment-joint.csv");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-membership.plan"), "experiment-membership.csv",
                "experiment-membership.csv");
        for (String window : List.of("1", "4")) {
            verifyDemo(List.of("pipeline", window), "pipeline-" + window + ".trace", "pipeline-" + window + "-trace.txt");
        }
        for (String mode : List.of("read-index", "follower")) {
            verifyDemo(List.of("readers", mode), "readers-" + mode + ".trace", "readers-" + mode + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-clients-v111.plan"), "experiment-clients-v111.csv",
                "experiment-clients-v111.csv");
        for (String policy : List.of("stop", "reregister")) {
            verifyDemo(List.of("sessions", policy), "sessions-" + policy + ".trace", "sessions-" + policy + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-expiry.plan"), "experiment-expiry.csv",
                "experiment-expiry.csv");
        for (String rate : List.of("1000", "100")) {
            verifyDemo(List.of("drift", "lease", rate), "drift-lease-" + rate + ".trace", "drift-lease-" + rate + "-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-lease.plan"), "experiment-lease.csv",
                "experiment-lease.csv");
        verifyDemo(List.of("timeline", "src/test/fixtures/experiment-confirmed.plan"), "experiment-confirmed-timeline.csv",
                "experiment-confirmed-timeline.csv");
        for (String mode : List.of("read-index", "follower")) {
            verifyDemo(List.of("readers", mode, "batchreads=on"), "readers-" + mode + "-batchreads.trace",
                    "readers-" + mode + "-batchreads-trace.txt");
        }
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-rounds.plan"), "experiment-rounds.csv",
                "experiment-rounds.csv");
        verifyDemo(List.of("pipeline", "4", "fifo=on"), "pipeline-4-fifo.trace", "pipeline-4-fifo-trace.txt");
        verifyDemo(List.of("pipeline", "4", "fifo=on", "seed=1", "jitter=2"), "pipeline-4-fifo-jitter2.trace",
                "pipeline-4-fifo-jitter2-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-fifo.plan"), "experiment-fifo.csv", "experiment-fifo.csv");
        // ADR-0029: fast followers, seeded drift, and a plan that names a drift and measures clocks.
        verifyDemo(List.of("drift", "lease", "4000", "clock=followers"), "drift-lease-followers-4000.trace",
                "drift-lease-followers-4000-trace.txt");
        verifyDemo(List.of("drift", "lease", "1000", "drift=300"), "drift-lease-1000-drift300.trace",
                "drift-lease-1000-drift300-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-clocks.plan"), "experiment-clocks.csv",
                "experiment-clocks.csv");
        // ADR-0030: retried clients under a bound of four at seed 0, and a retention plan.
        verifyDemo(List.of("sessions", "reregister", "retried=on", "maxsessions=4", "expiry=0"),
                "sessions-reregister-retried-maxsessions4.trace", "sessions-reregister-retried-maxsessions4-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-retention.plan"), "experiment-retention.csv",
                "experiment-retention.csv");
        // ADR-0031: a timeline with the committing series, its stall metrics after unconfirmed_ticks.
        verifyDemo(List.of("timeline", "src/test/fixtures/experiment-committing.plan"), "experiment-committing-timeline.csv",
                "experiment-committing-timeline.csv");
        // ADR-0035: serializable reads at the readers' homes, follower reads on servers in regions far from the
        // leader, and a plan over regions.
        verifyDemo(List.of("readers", "serializable"), "readers-serializable.trace", "readers-serializable-trace.txt");
        verifyDemo(List.of("readers", "follower", "regions=abbaa", "far=8"), "readers-follower-regions-abbaa-far8.trace",
                "readers-follower-regions-abbaa-far8-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-regions.plan"), "experiment-regions.csv",
                "experiment-regions.csv");
        // ADR-0036: clients that write a key and read it back at a near home, the leader far, each tracking the highest
        // index it has seen, and a plan over the read-back arms.
        verifyDemo(List.of("read-back", "serializable", "seen=on", "regions=abbaa", "far=8"),
                "read-back-serializable-seen-regions-abbaa-far8.trace", "read-back-serializable-seen-regions-abbaa-far8-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-seen.plan"), "experiment-seen.csv",
                "experiment-seen.csv");
        // ADR-0038: every server losing power at once with a disk of 4: writes persisted first, and answered early
        // (a committed write lost), and an election answered early at seed 1 (a second leader of term 1); a plan of them.
        verifyDemo(List.of("power-loss", "writes"), "power-loss-writes.trace", "power-loss-writes-trace.txt");
        verifyDemo(List.of("power-loss", "writes", "persist=later"), "power-loss-writes-later.trace",
                "power-loss-writes-later-trace.txt");
        verifyDemo(List.of("power-loss", "election", "persist=later", "seed=1"), "power-loss-election-later-seed1.trace",
                "power-loss-election-later-seed1-trace.txt");
        verifyDemo(List.of("experiment", "src/test/fixtures/experiment-disk.plan"), "experiment-disk.csv",
                "experiment-disk.csv");
        // ADR-0037: the time axis of four lab scripts as text, and the axis check of a plan of them.
        for (String script : List.of("lab-session", "lab-clients", "lab-membership", "lab-auto-transfer")) {
            verifyDemo(List.of("axis", "src/test/fixtures/" + script + ".script"), script + ".axis", script + "-axis.txt");
        }
        verifyDemo(List.of("axis-check", "src/test/fixtures/axis-check.plan"), "axis-check.csv", "axis-check.csv");
        // ADR-0039: run files replayed from their data alone, one of a lab session with its trace and one of a demo with
        // its trace's SHA-256 only; both written from class directories, so the build that wrote them is unknown. Then
        // the exit status: 1 for a file resealed after a control was changed (another run), 2 for a file with a byte
        // changed after it was written (refused before anything runs).
        verifyDemo(List.of("replay", "src/test/fixtures/lab-session.run"), "lab-session-replay.txt",
                "lab-session-replay.txt");
        verifyDemo(List.of("replay", "src/test/fixtures/replicate-seed2.run"), "replicate-seed2-replay.txt",
                "replicate-seed2-replay.txt");
        verifyStatus(List.of("replay", "src/test/fixtures/replicate-seed2-edited.run"), 1,
                "# replay mismatch: recorded 482 trace lines with sha256 cc09cd0c", "replicate-seed2-edited");
        verifyStatus(List.of("replay", "src/test/fixtures/replicate-seed2-changed.run"), 2,
                "Refused src/test/fixtures/replicate-seed2-changed.run: Line 25: the file changed after it was written",
                "replicate-seed2-changed");
        System.out.println("PASS: packaged demos matched their fixtures and repeated traces");
    }

    /** Runs the JAR twice; both outputs must equal the committed fixture (line endings normalized). */
    private static void verifyDemo(List<String> demoArguments, String fixture, String report)
            throws IOException, InterruptedException {
        var command = new ArrayList<>(List.of("-jar", JAR.toString()));
        command.addAll(demoArguments);
        String expected = normalize(Files.readString(FIXTURES.resolve(fixture), StandardCharsets.UTF_8));
        String first = normalize(runJava(command));
        String second = normalize(runJava(command));
        Files.writeString(BUILD.resolve(report), first, StandardCharsets.UTF_8);
        if (!expected.equals(first) || !first.equals(second)) {
            throw new IllegalStateException("Packaged demo differs from src/test/fixtures/" + fixture
                    + " or between runs; actual output is in build/" + report);
        }
    }

    /**
     * Runs the JAR once and checks its exit status: with {@code status} 2 (a refusal) the first line it printed as an
     * error, otherwise the last line of its output, must start with {@code prefix}. Both go to build/NAME.out and .err.
     */
    private static void verifyStatus(List<String> demoArguments, int status, String prefix, String name)
            throws IOException, InterruptedException {
        String executable = System.getProperty("os.name").startsWith("Windows") ? "java.exe" : "java";
        var command = new ArrayList<String>();
        command.add(Path.of(System.getProperty("java.home"), "bin", executable).toString());
        command.addAll(List.of("-jar", JAR.toString()));
        command.addAll(demoArguments);
        Path out = BUILD.resolve(name + ".out");
        Path err = BUILD.resolve(name + ".err");
        int exit = new ProcessBuilder(command).directory(ROOT.toFile()).redirectOutput(out.toFile())
                .redirectError(err.toFile()).start().waitFor();
        List<String> lines = normalize(Files.readString(status == 2 ? err : out, StandardCharsets.UTF_8)).lines()
                .toList();
        String line = lines.isEmpty() ? "" : status == 2 ? lines.getFirst() : lines.getLast();
        if (exit != status || !line.startsWith(prefix)) {
            throw new IllegalStateException("Packaged command " + String.join(" ", demoArguments) + " exited " + exit
                    + ", not " + status + ", or printed another line; see build/" + name + ".out and .err");
        }
    }

    private static String normalize(String text) {
        return text.replace("\r\n", "\n");
    }

    /**
     * Text-level guard for the determinism rules in deterministic packages: no UI,
     * sockets, I/O, wall time, concurrency, randomness, hash-ordered collections, or
     * references to higher-level chronos packages. The {@code ui} package may use
     * Swing/AWT but sees only {@code core} and {@code visualization} (ADR-0010); the
     * {@code chart} package may use AWT and sees no other chronos package (ADR-0011).
     * Comments and strings are ignored. A heuristic, not a compiler-accurate analysis.
     */
    private static void checkArchitecture() throws IOException {
        var errors = new ArrayList<String>();
        int checked = 0;
        for (var rule : new java.util.TreeMap<>(DETERMINISTIC_PACKAGES).entrySet()) {
            checked += checkPackage(rule.getKey(), NONDETERMINISTIC, rule.getValue(), errors);
        }
        int awt = 0;
        for (var rule : new java.util.TreeMap<>(AWT_PACKAGES).entrySet()) {
            awt += checkPackage(rule.getKey(), AWT_FORBIDDEN, rule.getValue(), errors);
        }
        if (!errors.isEmpty()) {
            throw new IllegalStateException(String.join(System.lineSeparator(), errors));
        }
        System.out.printf("PASS: architecture rules hold in %d deterministic-package sources and %d Swing/AWT sources%n",
                checked, awt);
    }

    /** Checks every source under one package directory; returns how many were checked. */
    private static int checkPackage(String name, Pattern forbiddenApis, String forbiddenPackages,
            List<String> errors) throws IOException {
        Path directory = ROOT.resolve("src/main/java/chronos").resolve(name);
        if (!Files.isDirectory(directory)) {
            return 0;
        }
        Pattern packages = Pattern.compile("\\bchronos\\.(" + forbiddenPackages + ")\\b");
        int checked = 0;
        for (Path source : filesUnder(directory, ".java")) {
            checked++;
            String code = Files.readString(source, StandardCharsets.UTF_8)
                    .replaceAll("(?s)/\\*.*?\\*/", "")
                    .replaceAll("//[^\\n]*", "")
                    .replaceAll("\"(?:\\\\.|[^\"\\\\])*\"", "\"\"");
            for (Pattern forbidden : List.of(forbiddenApis, packages)) {
                var match = forbidden.matcher(code);
                if (match.find()) {
                    errors.add(ROOT.relativize(source) + ": forbidden reference " + match.group());
                }
            }
        }
        return checked;
    }

    private static String runJava(List<String> arguments) throws IOException, InterruptedException {
        String executable = System.getProperty("os.name").startsWith("Windows") ? "java.exe" : "java";
        var command = new ArrayList<String>();
        command.add(Path.of(System.getProperty("java.home"), "bin", executable).toString());
        command.addAll(arguments);
        var process = new ProcessBuilder(command).directory(ROOT.toFile())
                .redirectError(ProcessBuilder.Redirect.INHERIT).start();
        String output = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
        if (process.waitFor() != 0) {
            System.err.print(output);
            throw new IllegalStateException("Java process failed: " + String.join(" ", arguments));
        }
        return output;
    }

    /** File-target and required-field checks, not external URL/anchor or full YAML validation. */
    private static void checkDocs() throws IOException {
        var errors = new ArrayList<String>();
        int links = 0;
        List<Path> notes = filesUnder(ROOT, ".md");
        Pattern link = Pattern.compile("(?<!!)\\[[^\\]\\n]*\\]\\(([^)\\n]+)\\)");
        Pattern frontmatter = Pattern.compile("\\A---\\r?\\n(.*?)\\r?\\n---", Pattern.DOTALL);
        for (Path note : notes) {
            String body = Files.readString(note, StandardCharsets.UTF_8);
            Path relative = ROOT.relativize(note);
            if (relative.startsWith("docs") && !note.getFileName().toString().equals("README.md")) {
                var header = frontmatter.matcher(body);
                if (!header.find()) {
                    errors.add(relative + ": missing frontmatter");
                } else {
                    for (String field : List.of("title", "type", "status", "created", "updated", "tags")) {
                        if (!Pattern.compile("^" + field + ":\\s*\\S", Pattern.MULTILINE)
                                .matcher(header.group(1)).find()) {
                            errors.add(relative + ": missing " + field);
                        }
                    }
                }
            }
            body = body.replaceAll("(?ms)^```[^\\n]*\\n.*?^```\\s*$", "");
            var matches = link.matcher(body);
            while (matches.find()) {
                String raw = matches.group(1).trim();
                String target = raw.startsWith("<") && raw.contains(">")
                        ? raw.substring(1, raw.indexOf('>')) : raw.split("\\s+", 2)[0];
                if (target.matches("^[A-Za-z][A-Za-z0-9+.-]*:.*") || target.startsWith("//")) {
                    continue;
                }
                String local = target.split("[?#]", 2)[0];
                if (local.isEmpty()) {
                    continue;
                }
                links++;
                local = java.net.URLDecoder.decode(local.replace("+", "%2B"), StandardCharsets.UTF_8);
                Path destination = note.getParent().resolve(local).normalize();
                if (!destination.startsWith(ROOT) || !Files.exists(destination)) {
                    errors.add(relative + ": invalid local target " + target);
                }
            }
        }
        if (!errors.isEmpty()) {
            throw new IllegalStateException(String.join(System.lineSeparator(), errors));
        }
        System.out.printf("PASS: %d Markdown files, %d local links; note metadata present%n",
                notes.size(), links);
    }

    private static List<Path> filesUnder(Path directory, String suffix) throws IOException {
        var result = new ArrayList<Path>();
        Files.walkFileTree(directory, new SimpleFileVisitor<>() {
            @Override
            public FileVisitResult preVisitDirectory(Path dir, BasicFileAttributes attributes) {
                return !dir.equals(directory) && EXCLUDED.contains(dir.getFileName().toString())
                        ? FileVisitResult.SKIP_SUBTREE : FileVisitResult.CONTINUE;
            }

            @Override
            public FileVisitResult visitFile(Path file, BasicFileAttributes attributes) {
                if (attributes.isRegularFile() && file.toString().endsWith(suffix)) {
                    result.add(file);
                }
                return FileVisitResult.CONTINUE;
            }
        });
        result.sort(Comparator.naturalOrder());
        return List.copyOf(result);
    }

    private static void deleteTree(Path directory) throws IOException {
        if (!Files.exists(directory)) {
            return;
        }
        try (var paths = Files.walk(directory)) {
            for (Path path : paths.sorted(Comparator.reverseOrder()).toList()) {
                Files.delete(path);
            }
        }
    }
}
