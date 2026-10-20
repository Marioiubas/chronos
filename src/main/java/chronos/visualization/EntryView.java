package chronos.visualization;

import java.util.Objects;

/** One log entry as a node holds it; {@code committed} is relative to that node's commit index. */
public record EntryView(long index, long term, String command, boolean committed) {
    public EntryView {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
    }
}
