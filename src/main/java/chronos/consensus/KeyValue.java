package chronos.consensus;

import java.util.List;
import java.util.Map;

/**
 * The key-value view of a state machine's applied commands (ADR-0018): {@code key=value} sets
 * the key; a command without {@code =}, such as the no-op, sets nothing. Used by servers to
 * answer reads and by the monitor to check them, so both read the same way.
 */
final class KeyValue {
    private KeyValue() {}

    /**
     * Applies one executed command to a key-value state (ADR-0020): {@code key=value} sets the key
     * named before the first {@code =}; a command without one sets nothing. Keys never contain
     * {@code =} ({@link ClientQuery#requireKey}), so this agrees with {@link #valueOf}.
     */
    static void apply(Map<String, String> values, String command) {
        int equals = command.indexOf('=');
        if (equals >= 0) {
            values.put(command.substring(0, equals), command.substring(equals + 1));
        }
    }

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
