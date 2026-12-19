import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import javax.tools.ToolProvider;

/**
 * Runs every command that Java's {@code verify} checks against its packaged JAR through any executable, and compares
 * the output with the committed fixtures.
 *
 * <p>The list is not copied. This program reads the body of {@code verifyDemos()} from {@code tools/Chronos.java} each
 * time, wraps it in a class whose {@code verifyDemo} and {@code verifyStatus} run the given executable instead of the
 * JAR, and compiles and runs that class with the JDK's own compiler. A change to Java's list therefore changes this
 * sweep too.
 *
 * <p>Run from the repository root:
 *
 * <pre>
 * java rust/tests/jdk/ParitySweep.java rust/target/release/chronos
 * java rust/tests/jdk/ParitySweep.java java -jar build/chronos.jar
 * </pre>
 *
 * Each check prints {@code SAME} or {@code DIFF}. The last line counts both. The exit status is 0 only when every check
 * holds. As in {@code verify}, {@code verifyDemo} runs each command twice; both outputs must equal the fixture, with
 * line endings normalized.
 */
public class ParitySweep {
    private static final String START = "private static void verifyDemos()";
    private static final String END = "System.out.println(\"PASS: packaged demos";

    public static void main(String[] args) throws Exception {
        if (args.length == 0) {
            throw new IllegalArgumentException("Usage: java rust/tests/jdk/ParitySweep.java EXECUTABLE [ARGUMENT...]");
        }
        String tool = Files.readString(Path.of("tools/Chronos.java"), StandardCharsets.UTF_8);
        int start = tool.indexOf(START);
        int end = tool.indexOf(END, start);
        if (start < 0 || end < 0) {
            throw new IllegalStateException("verifyDemos() was not found in tools/Chronos.java");
        }
        String body = tool.substring(tool.indexOf('{', start) + 1, end);
        Path dir = Files.createTempDirectory("parity-sweep");
        Path source = dir.resolve("Sweep.java");
        Files.writeString(source, TEMPLATE.replace("BODY", body), StandardCharsets.UTF_8);
        int compiled = ToolProvider.getSystemJavaCompiler().run(null, null, null, "-d", dir.toString(),
                source.toString());
        if (compiled != 0) {
            throw new IllegalStateException("The extracted verifyDemos() did not compile");
        }
        try (var loader = new java.net.URLClassLoader(new java.net.URL[] {dir.toUri().toURL()})) {
            Object failures = loader.loadClass("Sweep").getMethod("sweep", List.class).invoke(null, List.of(args));
            System.exit((Integer) failures == 0 ? 0 : 1);
        }
    }

    private static final String TEMPLATE = """
            import java.nio.charset.StandardCharsets;
            import java.nio.file.*;
            import java.util.*;

            public class Sweep {
                static final Path FIXTURES = Path.of("src/test/fixtures");
                static List<String> executable;
                static int checks;
                static int failures;

                public static int sweep(List<String> command) throws Exception {
                    executable = command;
                    verifyDemos();
                    System.out.println("checks=" + checks + " failures=" + failures + " executable="
                            + String.join(" ", command));
                    return failures;
                }

                static String normalize(String text) {
                    return text.replace("\\r\\n", "\\n");
                }

                static String[] run(List<String> arguments) throws Exception {
                    var command = new ArrayList<>(executable);
                    command.addAll(arguments);
                    Path out = Files.createTempFile("sweep", ".out");
                    Path err = Files.createTempFile("sweep", ".err");
                    int code = new ProcessBuilder(command).redirectOutput(out.toFile()).redirectError(err.toFile())
                            .start().waitFor();
                    String[] result = {Files.readString(out), Files.readString(err), Integer.toString(code)};
                    Files.delete(out);
                    Files.delete(err);
                    return result;
                }

                static void verifyDemo(List<String> arguments, String fixture, String report) throws Exception {
                    checks++;
                    String expected = normalize(Files.readString(FIXTURES.resolve(fixture), StandardCharsets.UTF_8));
                    String[] first = run(arguments);
                    String[] second = run(arguments);
                    boolean same = expected.equals(normalize(first[0])) && first[0].equals(second[0])
                            && first[2].equals("0");
                    System.out.println((same ? "SAME " : "DIFF ") + fixture + " <- " + String.join(" ", arguments));
                    if (!same) {
                        failures++;
                    }
                }

                static void verifyStatus(List<String> arguments, int status, String prefix, String name)
                        throws Exception {
                    checks++;
                    String[] result = run(arguments);
                    List<String> lines = normalize(status == 2 ? result[1] : result[0]).lines().toList();
                    String line = lines.isEmpty() ? "" : status == 2 ? lines.getFirst() : lines.getLast();
                    boolean same = Integer.parseInt(result[2]) == status && line.startsWith(prefix);
                    System.out.println((same ? "SAME " : "DIFF ") + name + " exit " + result[2] + " <- "
                            + String.join(" ", arguments));
                    if (!same) {
                        failures++;
                    }
                }

                static void verifyDemos() throws Exception {
                    BODY
                }
            }
            """;
}
