package chronos.consensus;

import java.util.Locale;
import java.util.Objects;

/**
 * How a {@link RaftClient} keeps a registered session (ADR-0023; Ongaro 2014, §6.3): it registers
 * before its first operation, sends a keep-alive each {@code keepAlive} ticks that pass with nothing
 * outstanding (0 for none), and after its session expires does what {@code afterExpiry} says.
 */
public record SessionPolicy(long keepAlive, AfterExpiry afterExpiry) {
    /** What a client does once told its session expired. */
    public enum AfterExpiry {
        /** Gives up every operation outstanding or waiting, and any handed to it later (LogCabin crashes the client). */
        STOP,
        /**
         * Registers again and resends its outstanding operations in the new session, with new numbers: a
         * command that ran before the expiry may run twice.
         */
        REREGISTER;

        /** {@code stop} or {@code reregister}. */
        public String label() {
            return name().toLowerCase(Locale.ROOT);
        }

        /** The choice with this label. */
        public static AfterExpiry parse(String label) {
            for (AfterExpiry choice : values()) {
                if (choice.label().equals(label)) {
                    return choice;
                }
            }
            throw new IllegalArgumentException("Expected stop or reregister but got " + label);
        }
    }

    public SessionPolicy {
        if (keepAlive < 0) {
            throw new IllegalArgumentException("A keep-alive interval is 0 (none) or a number of ticks, not " + keepAlive);
        }
        Objects.requireNonNull(afterExpiry, "afterExpiry");
    }
}
