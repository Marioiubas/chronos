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
    private static final String APP = "chronos.app.ChronosApplication";
    private static final Set<String> EXCLUDED = Set.of(".git", "build", ".tooling", ".local");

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
                case "check-docs" -> checkDocs();
                case "clean" -> deleteTree(BUILD);
                case "verify" -> {
                    deleteTree(BUILD);
                    build();
                    test();
                    checkDocs();
                    verifyDemo();
                    System.out.println("PASS: complete JDK-only foundation verification");
                }
                default -> throw new IllegalArgumentException(
                        "Tasks: verify, build, test, run, check-docs, clean");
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
        manifest.getMainAttributes().put(Attributes.Name.IMPLEMENTATION_VERSION, "0.1.0-SNAPSHOT");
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
        System.out.println("Built build/chronos.jar");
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

    private static void verifyDemo() throws IOException, InterruptedException {
        String expected = String.join(System.lineSeparator(), "tick=2 event=earlier",
                "tick=10 event=first-at-ten", "tick=10 event=second-at-ten")
                + System.lineSeparator();
        String first = runJava(List.of("-jar", JAR.toString()));
        String second = runJava(List.of("-jar", JAR.toString()));
        if (!expected.equals(first) || !first.equals(second)) {
            throw new IllegalStateException("Packaged demo output differs from expected/repeated trace");
        }
        Files.writeString(BUILD.resolve("demo-trace.txt"), first, StandardCharsets.UTF_8);
        System.out.println("PASS: packaged demo matched expected output and repeated trace");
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
