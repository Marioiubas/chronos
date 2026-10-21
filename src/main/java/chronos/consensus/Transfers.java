package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.Optional;

/**
 * Every leadership transfer of a trace and how it ended (ADR-0019), for the demos and the
 * metrics alike. A transfer is decided by whichever comes first after it starts: its leader's
 * {@link TransferAborted}, or the first leader observed in a later term, which completes it if
 * that leader is the target and fails it otherwise. A later event changes nothing. A transfer
 * still undecided when the trace ends has failed too.
 */
public final class Transfers {
    private Transfers() {}

    /** How a transfer ended. */
    public enum Result {
        /** The first leader of a later term was the target, before any abort. */
        COMPLETED,
        /** The leader aborted it after the transfer timeout. */
        ABORTED,
        /** Another node led a later term first, or nothing decided it before the trace ended. */
        FAILED
    }

    /**
     * One transfer: who started it, when, in which term and to whom; its result; and when the
     * result became known, or null for a transfer the trace left undecided.
     */
    public record Outcome(SimTime startedAt, NodeId leader, TransferStarted transfer, Result result, SimTime endedAt) {
        public Outcome {
            Objects.requireNonNull(startedAt, "startedAt");
            Objects.requireNonNull(leader, "leader");
            Objects.requireNonNull(transfer, "transfer");
            Objects.requireNonNull(result, "result");
            if (endedAt == null && result != Result.FAILED) {
                throw new IllegalArgumentException("Only a failed transfer can be undecided");
            }
        }

        /** Ticks from the start until the result was known; only for a decided transfer. */
        public long ticks() {
            if (endedAt == null) {
                throw new IllegalStateException("An undecided transfer has no duration");
            }
            return endedAt.ticks() - startedAt.ticks();
        }
    }

    /** Every transfer of the trace, in the order they started. */
    public static List<Outcome> of(List<TraceEvent> trace) {
        var outcomes = new ArrayList<Outcome>();
        // The positions in outcomes of the transfers not decided yet.
        var open = new ArrayList<Integer>();
        for (TraceEvent event : trace) {
            switch (event) {
                case TraceEvent.Observed(SimTime time, NodeId node, TransferStarted transfer) -> {
                    open.add(outcomes.size());
                    outcomes.add(new Outcome(time, node, transfer, Result.FAILED, null));
                }
                case TraceEvent.Observed(SimTime time, NodeId node, TransferAborted aborted) -> {
                    // A term has one leader, so the term names the transfer. A cut-off leader may abort after
                    // a later leader was already observed; the transfer then stays decided, since that came first.
                    Optional<Integer> position = open.stream()
                            .filter(index -> outcomes.get(index).transfer().term() == aborted.term()).findFirst();
                    if (position.isPresent()) {
                        open.remove(position.get());
                        outcomes.set(position.get(), decide(outcomes.get(position.get()), Result.ABORTED, time));
                    } else if (outcomes.stream().noneMatch(outcome -> outcome.transfer().term() == aborted.term())) {
                        throw new IllegalArgumentException(node + " aborted a transfer it never started");
                    }
                }
                case TraceEvent.Observed(SimTime time, NodeId node, RaftState state) when state.role() == Role.LEADER -> {
                    for (Integer position : List.copyOf(open)) {
                        Outcome transfer = outcomes.get(position);
                        if (state.term() > transfer.transfer().term()) {
                            open.remove(position);
                            outcomes.set(position, decide(transfer,
                                    node.equals(transfer.transfer().target()) ? Result.COMPLETED : Result.FAILED, time));
                        }
                    }
                }
                default -> { }
            }
        }
        return List.copyOf(outcomes);
    }

    private static Outcome decide(Outcome transfer, Result result, SimTime at) {
        return new Outcome(transfer.startedAt(), transfer.leader(), transfer.transfer(), result, at);
    }
}
