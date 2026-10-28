package chronos.experiment;

import chronos.consensus.RaftMessage;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import static chronos.testing.TestSupport.*;

/** ADR-0034 in plans: bandwidth and chunk in cluster lines, metrics sizes, and chunk replies in the timeline. */
public final class SizesTest {
    public static List<TestCase> cases() {
        var suite = new SizesTest();
        return List.of(
                new TestCase("SizesTest.aChunkReplyIsHearingForTheConfirmedSeries", suite::aChunkReplyIsHearingForTheConfirmedSeries)
        );
    }

    private void aChunkReplyIsHearingForTheConfirmedSeries() {
        // n1 leads term 1 of three from t=1 and hears only n2's answers to chunks, at t=2 and t=4: with a window of 3
        // ticks it is confirmed at ticks 2-4 and 4-6, as with an AppendReply. An answer of another term (t=5) is not
        // hearing, so tick 7 is not confirmed.
        var trace = new ArrayList<TraceEvent>();
        trace.add(new TraceEvent.Observed(new SimTime(1), new NodeId(1), new RaftState(1, Role.LEADER, null, null)));
        trace.add(delivered(2, 2, 1, new RaftMessage.SnapshotReply(1, 6, 2)));
        trace.add(delivered(4, 2, 1, new RaftMessage.SnapshotReply(1, 6, 4)));
        trace.add(delivered(5, 2, 1, new RaftMessage.SnapshotReply(0, 6, 4))); // another term: not hearing
        var members = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
        var timeline = Timeline.of(trace, members, 9, 3);
        var confirmed = new ArrayList<Long>();
        for (long tick = 0; tick <= 9; tick++) {
            confirmed.add(timeline.value(Series.CONFIRMED, tick));
        }
        assertEquals(List.of(0L, 0L, 1L, 1L, 1L, 1L, 1L, 0L, 0L, 0L), confirmed);
    }

    private static TraceEvent delivered(long tick, int from, int to, MessageBody body) {
        return new TraceEvent.Delivered(new SimTime(tick), new Message(tick, new NodeId(from), new NodeId(to),
                new SimTime(tick - 1), body));
    }
}
