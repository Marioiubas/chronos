package chronos.consensus;

import java.util.Locale;
import java.util.Objects;

/**
 * How a {@link RaftClient} keeps a registered session (ADR-0023; Ongaro 2014, §6.3): it registers
 * before its first operation, sends a keep-alive each {@code keepAlive} ticks that pass with nothing
 * outstanding (0 for none), and after its session expires does what {@code afterExpiry} says.
 *
 * <p>With {@code retried} (ADR-0030) it retries its own session requests like an exactly-once write:
 * every attempt of one registration carries the same number, so the servers can tell a copy from a
 * new registration, and a keep-alive is sent again with its number until it is answered, to the hint
 * after a refusal and to the next server after the retry timeout. Without it, each attempt of a
 * registration has a new number and a keep-alive is never retried, as before.
 */
public record SessionPolicy(long keepAlive, AfterExpiry afterExpiry, boolean retried) {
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

    /** A policy whose registrations and keep-alives are retried as before ADR-0030. */
    public SessionPolicy(long keepAlive, AfterExpiry afterExpiry) {
        this(keepAlive, afterExpiry, false);
    }

    /** The same policy with its session requests retried like an exactly-once write (ADR-0030), or as before. */
    public SessionPolicy withRetries(boolean enabled) {
        return new SessionPolicy(keepAlive, afterExpiry, enabled);
    }
}
