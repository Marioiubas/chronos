package chronos.consensus;

import java.util.List;

/**
 * The key-value view of a state machine's applied commands (ADR-0018): {@code key=value} sets
 * the key; a command without {@code =}, such as the no-op, sets nothing. Used by servers to
 * answer reads and by the monitor to check them, so both read the same way.
 */
final class KeyValue {
    private KeyValue() {}

    /** The value the last command that set {@code key} gave it, or null if none did. */
    static String valueOf(List<String> commands, String key) {
        String prefix = key + "=";
        for (int i = commands.size() - 1; i >= 0; i--) {
            if (commands.get(i).startsWith(prefix)) {
                return commands.get(i).substring(prefix.length());
            }
        }
        return null;
    }
}
