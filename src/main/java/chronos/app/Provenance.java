package chronos.app;

import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.util.jar.Attributes;
import java.util.jar.Manifest;

/**
 * Which code produced a result (ADR-0011): the commit and source digest that {@code build}
 * wrote into the JAR manifest, and the running Java version. Outside a JAR (tests run
 * from class directories) the first two are {@code unknown}.
 */
record Provenance(String revision, String sourceDigest, String java) {
    static final String UNKNOWN = "unknown";

    static Provenance current() {
        try (InputStream in = ChronosApplication.class.getResourceAsStream("/META-INF/MANIFEST.MF")) {
            if (in == null) {
                return new Provenance(UNKNOWN, UNKNOWN, Runtime.version().toString());
            }
            Attributes main = new Manifest(in).getMainAttributes();
            return new Provenance(orUnknown(main.getValue("Chronos-Revision")),
                    orUnknown(main.getValue("Chronos-Source-Digest")), Runtime.version().toString());
        } catch (IOException unreadable) {
            throw new UncheckedIOException("Cannot read the JAR manifest", unreadable);
        }
    }

    /** The first line of a result file, for example {@code # chronos-results/1 experiment=x runs=80 ...}. */
    String line(String experiment, int runs) {
        return "# chronos-results/1 experiment=" + experiment + " runs=" + runs + " revision=" + revision
                + " sources=" + sourceDigest + " java=" + java;
    }

    private static String orUnknown(String value) {
        return value == null || value.isBlank() ? UNKNOWN : value;
    }
}
