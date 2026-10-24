package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import chronos.network.NetworkConditions;
import chronos.network.Observation;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** One real RaftClient (n4) against scripted servers n1 to n3 that answer by plan (ADR-0016). Latency 1. */
public final class RaftClientTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);

    /** A message a scripted server sends at tick {@code at} (at >= 1). */
    record Planned(long at, NodeId to, MessageBody body) {}

    /** Sends its plan via timers and records what it receives. */
    private static final class Server implements NodeBehavior {
        private final List<Planned> plan;
        private final List<String> received = new ArrayList<>();

        private Server(List<Planned> plan) {
            this.plan = plan;
        }

        @Override
        public void onStart(NodeContext context) {
            for (int i = 0; i < plan.size(); i++) {
                context.startTimer("send-" + i, plan.get(i).at());
            }
        }

        @Override
        public void onTimer(NodeContext context, String timer) {
            Planned planned = plan.get(Integer.parseInt(timer.substring("send-".length())));
            context.send(planned.to(), planned.body());
        }

        @Override
        public void onMessage(NodeContext context, Message message) {
            received.add("t=" + context.now().ticks() + " " + message.body());
        }
    }

    record Setup(SimulatedNetwork network, Map<NodeId, Server> servers) {
        /** What every server received, as {@code nX t=T body}, in server order. */
        List<String> requests() {
            var all = new ArrayList<String>();
            servers.forEach((id, server) -> server.received.forEach(line -> all.add(id + " " + line)));
            return all;
        }

        /** The client's observations, rendered with their tick. */
        List<String> notes() {
            var notes = new ArrayList<String>();
            for (TraceEvent event : network.trace()) {
                if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, Observation observation)
                        && node.equals(N4)) {
                    notes.add("t=" + time.ticks() + " " + observation);
                }
            }
            return notes;
        }
    }

    /** n4 is the client, starting at t=1; nodes 1-3 (and any others) are scripted. */
    static Setup setup(int size, RaftClient client, Map<NodeId, List<Planned>> plans) {
        var servers = new TreeMap<NodeId, Server>();
        var network = new SimulatedNetwork(Topology.fullMesh(size, 1), id -> {
            if (id.equals(N4)) {
                return client;
            }
            var server = new Server(plans.getOrDefault(id, List.of()));
            servers.put(id, server);
            return server;
        }, NetworkConditions.FIXED);
        network.start();
        return new Setup(network, servers);
    }

    /** The client's timer firings, as {@code t=T name}. */
    static List<String> timers(Setup setup) {
        var fired = new ArrayList<String>();
        for (TraceEvent event : setup.network().trace()) {
            if (event instanceof TraceEvent.TimerFired(SimTime time, NodeId node, String name) && node.equals(N4)) {
                fired.add("t=" + time.ticks() + " " + name);
            }
        }
        return fired;
    }

    private static RaftClient client(RaftClient.Mode mode, long timeout, String... commands) {
        return new RaftClient(SERVERS, List.of(commands), mode, 1, timeout);
    }

    private static ClientReply refused(long sequence, NodeId hint) {
        return new ClientReply(sequence, false, hint);
    }

    private static ClientReply applied(long sequence, NodeId leader) {
        return new ClientReply(sequence, true, leader);
    }

    public static List<TestCase> cases() {
        var suite = new RaftClientTest();
        return List.of(
                new TestCase("RaftClientTest.completesInOrderAndFollowsTheLeader", suite::completesInOrderAndFollowsTheLeader),
                new TestCase("RaftClientTest.refusalsFollowTheHintOrTheNextServer", suite::refusalsFollowTheHintOrTheNextServer),
                new TestCase("RaftClientTest.timeoutsTryTheNextServerWithTheSameNumber", suite::timeoutsTryTheNextServerWithTheSameNumber),
                new TestCase("RaftClientTest.atLeastOnceRetriesWithNewNumbersAndAcceptsAnyOfThem", suite::atLeastOnceRetriesWithNewNumbersAndAcceptsAnyOfThem),
                new TestCase("RaftClientTest.atMostOnceGivesUpOnARefusalOrATimeout", suite::atMostOnceGivesUpOnARefusalOrATimeout),
                new TestCase("RaftClientTest.staleAnswersAreIgnored", suite::staleAnswersAreIgnored),
                new TestCase("RaftClientTest.validatesItsSetupAndWhatReachesIt", suite::validatesItsSetupAndWhatReachesIt),
                new TestCase("RaftClientTest.readsAreQueriesObservedWithTheirAnswer", suite::readsAreQueriesObservedWithTheirAnswer),
                new TestCase("RaftClientTest.readsAreRetriedInEveryModeWithNewNumbers", suite::readsAreRetriedInEveryModeWithNewNumbers),
                new TestCase("RaftClientTest.inputsQueueBehindTheCurrentOperation", suite::inputsQueueBehindTheCurrentOperation),
                new TestCase("RaftClientTest.validatesReadsAndWhichReplyAnswersThem", suite::validatesReadsAndWhichReplyAnswersThem),
                new TestCase("RaftClientTest.aWindowKeepsSeveralOutstandingEachRetriedOnItsOwn", suite::aWindowKeepsSeveralOutstandingEachRetriedOnItsOwn),
                new TestCase("RaftClientTest.theFloorIsTheLowestWriteWithoutASuccess", suite::theFloorIsTheLowestWriteWithoutASuccess),
                new TestCase("RaftClientTest.followerReadsStartAtHomeAndRetryLikeAnyRead", suite::followerReadsStartAtHomeAndRetryLikeAnyRead),
                new TestCase("RaftClientTest.validatesItsPolicy", suite::validatesItsPolicy),
                new TestCase("RaftClientTest.outcomesFollowEachOperation", suite::outcomesFollowEachOperation),
                new TestCase("RaftClientTest.aFifoClientNamesItsOutstandingPreviousWrite", suite::aFifoClientNamesItsOutstandingPreviousWrite),
                new TestCase("RaftClientTest.aFifoClientWithAWindowOfOneSendsWhatAnyClientSends", suite::aFifoClientWithAWindowOfOneSendsWhatAnyClientSends)
        );
    }

    private void completesInOrderAndFollowsTheLeader() {
        // n2, not the server asked, answers that the leader (n2) applied it: the next command goes to n2.
        var setup = setup(4, client(RaftClient.Mode.EXACTLY_ONCE, 10, "a", "b"), Map.of(
                N2, List.of(new Planned(3, N4, applied(1, N2)), new Planned(6, N4, applied(2, N2)))));
        setup.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n2 t=5 ClientRequest[sequence=2, command=b]"),
                setup.requests());
        assertEquals(List.of("t=4 CommandCompleted[command=a, attempts=1]", "t=7 CommandCompleted[command=b, attempts=1]"),
                setup.notes());
    }

    private void refusalsFollowTheHintOrTheNextServer() {
        // n1 points to n3; n3 knows no leader, so the client goes on to the server after n3: n1.
        var setup = setup(4, client(RaftClient.Mode.EXACTLY_ONCE, 10, "a"), Map.of(
                N1, List.of(new Planned(2, N4, refused(1, N3)), new Planned(6, N4, applied(1, N1))),
                N3, List.of(new Planned(4, N4, refused(1, null)))));
        setup.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n1 t=6 ClientRequest[sequence=1, command=a]",
                "n3 t=4 ClientRequest[sequence=1, command=a]"), setup.requests());
        assertEquals(List.of("t=7 CommandCompleted[command=a, attempts=3]"), setup.notes());
    }

    private void timeoutsTryTheNextServerWithTheSameNumber() {
        var setup = setup(4, client(RaftClient.Mode.EXACTLY_ONCE, 5, "a"), Map.of());
        setup.network().runUntil(new SimTime(18), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n1 t=17 ClientRequest[sequence=1, command=a]",
                "n2 t=7 ClientRequest[sequence=1, command=a]", "n3 t=12 ClientRequest[sequence=1, command=a]"),
                setup.requests());
        assertEquals(List.of(), setup.notes());
    }

    private void atLeastOnceRetriesWithNewNumbersAndAcceptsAnyOfThem() {
        // Request 1 times out at t=6; request 2 goes to n2. The late success for request 1 completes the command,
        // and n2's success for request 2 is then an answer about an earlier command.
        var setup = setup(4, client(RaftClient.Mode.AT_LEAST_ONCE, 5, "a"), Map.of(
                N1, List.of(new Planned(8, N4, applied(1, N1))),
                N2, List.of(new Planned(9, N4, applied(2, N2)))));
        setup.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n2 t=7 ClientRequest[sequence=2, command=a]"),
                setup.requests());
        assertEquals(List.of("t=9 CommandCompleted[command=a, attempts=2]"), setup.notes());
    }

    private void atMostOnceGivesUpOnARefusalOrATimeout() {
        var setup = setup(4, client(RaftClient.Mode.AT_MOST_ONCE, 5, "a", "b", "c"), Map.of(
                N1, List.of(new Planned(2, N4, refused(1, N2))),
                N3, List.of(new Planned(10, N4, applied(3, N3)))));
        setup.network().runUntil(new SimTime(40), 1000);
        // a is refused (go to the hint, n2), b times out (go to the next server, n3), c succeeds.
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n2 t=4 ClientRequest[sequence=2, command=b]",
                "n3 t=9 ClientRequest[sequence=3, command=c]"), setup.requests());
        assertEquals(List.of("t=3 CommandAbandoned[command=a]", "t=8 CommandAbandoned[command=b]",
                "t=11 CommandCompleted[command=c, attempts=1]"), setup.notes());
    }

    private void staleAnswersAreIgnored() {
        // Request 1 to n1 times out at t=6 and goes to n2. n1's late refusal (pointing to n3) no longer matters,
        // and a second success for request 1 arrives after the client has moved on to b.
        var setup = setup(4, client(RaftClient.Mode.EXACTLY_ONCE, 5, "a", "b"), Map.of(
                N1, List.of(new Planned(7, N4, refused(1, N3))),
                N2, List.of(new Planned(8, N4, applied(1, N2)), new Planned(10, N4, applied(1, N2)))));
        setup.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n2 t=7 ClientRequest[sequence=1, command=a]",
                "n2 t=10 ClientRequest[sequence=2, command=b]"), setup.requests());
        assertEquals(List.of("t=9 CommandCompleted[command=a, attempts=2]"), setup.notes());
    }

    private void validatesItsSetupAndWhatReachesIt() {
        var mode = RaftClient.Mode.EXACTLY_ONCE;
        assertThrows(IllegalArgumentException.class, () -> new RaftClient(List.of(), List.of("a"), mode, 1, 5));
        assertThrows(IllegalArgumentException.class, () -> new RaftClient(List.of(N1, N1), List.of("a"), mode, 1, 5));
        assertThrows(IllegalArgumentException.class, () -> new RaftClient(SERVERS, List.of("a", "a"), mode, 1, 5));
        assertThrows(IllegalArgumentException.class, () -> new RaftClient(SERVERS, List.of("a"), mode, 0, 5));
        assertThrows(IllegalArgumentException.class, () -> new RaftClient(SERVERS, List.of("a"), mode, 1, 0));
        assertThrows(NullPointerException.class, () -> new RaftClient(SERVERS, List.of("a"), null, 1, 5));
        var client = new RaftClient(List.of(N3, N1, N2), List.of("a"), mode, 1, 5);
        assertEquals(SERVERS, client.servers());
        assertEquals(List.of("a"), client.commands());
        assertEquals(mode, client.mode());
        // A client with nothing to send stays silent.
        var idle = setup(4, client(mode, 5), Map.of());
        idle.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of(), idle.requests());
        // A client may not be one of its own servers.
        var ownServer = setup(4, new RaftClient(List.of(N1, N4), List.of("a"), mode, 1, 5), Map.of());
        assertThrows(IllegalStateException.class, () -> ownServer.network().runUntil(new SimTime(1), 1000));
        // It keeps nothing on disk, so it refuses to recover.
        var crashed = setup(4, client(mode, 5, "a"), Map.of());
        crashed.network().scheduleCrash(new SimTime(3), N4);
        crashed.network().scheduleRecover(new SimTime(4), N4);
        assertThrows(IllegalStateException.class, () -> crashed.network().runUntil(new SimTime(5), 1000));
        // Only replies from its servers reach it.
        var foreign = setup(4, client(mode, 5, "a"), Map.of(N1, List.of(new Planned(1, N4, new ClientRequest(1, "x")))));
        assertThrows(IllegalArgumentException.class, () -> foreign.network().runUntil(new SimTime(3), 1000));
        var stranger = setup(5, client(mode, 5, "a"), Map.of(N5, List.of(new Planned(1, N4, applied(1, N5)))));
        assertThrows(IllegalArgumentException.class, () -> stranger.network().runUntil(new SimTime(3), 1000));
    }

    private static RaftClient reader(RaftClient.Mode mode, ReadMode readMode, long start, long timeout, String... operations) {
        return new RaftClient(SERVERS, List.of(operations), mode, readMode, start, timeout);
    }

    private void readsAreQueriesObservedWithTheirAnswer() {
        // A write, then a read of x: the read is a query in the client's mode, never a request.
        var setup = setup(4, reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, 1, 10, "a", "?x"), Map.of(
                N1, List.of(new Planned(2, N4, applied(1, N1)), new Planned(5, N4, QueryReply.answer(2, "1", 3, N1)))));
        setup.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]", "n1 t=4 ClientQuery[sequence=2, key=x, mode=LOCAL]"),
                setup.requests());
        assertEquals(List.of("t=3 CommandCompleted[command=a, attempts=1]",
                "t=6 QueryAnswered[key=x, value=1, index=3, mode=LOCAL, invokedAt=3, attempts=1]"), setup.notes());
    }

    private void readsAreRetriedInEveryModeWithNewNumbers() {
        // Even at most once: a timeout and a refusal each lead to a new query; the first query's tick is kept.
        var setup = setup(4, reader(RaftClient.Mode.AT_MOST_ONCE, ReadMode.READ_INDEX, 1, 5, "?x"), Map.of(
                N2, List.of(new Planned(7, N4, QueryReply.refused(2, N3))),
                N3, List.of(new Planned(9, N4, QueryReply.answer(3, null, 0, N3)))));
        setup.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("n1 t=2 ClientQuery[sequence=1, key=x, mode=READ_INDEX]",
                "n2 t=7 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
                "n3 t=9 ClientQuery[sequence=3, key=x, mode=READ_INDEX]"), setup.requests());
        assertEquals(List.of("t=10 QueryAnswered[key=x, value=null, index=0, mode=READ_INDEX, invokedAt=1, attempts=3]"),
                setup.notes());
    }

    private void inputsQueueBehindTheCurrentOperation() {
        // Before the start tick an input only queues; after it, inputs wait for the operation in progress.
        var setup = setup(4, reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, 5, 10, "a"), Map.of(
                N1, List.of(new Planned(6, N4, applied(1, N1)), new Planned(8, N4, QueryReply.answer(2, "b", 2, N1)),
                        new Planned(10, N4, applied(3, N1)))));
        setup.network().scheduleInput(new SimTime(2), N4, new ClientCommand("?x"));
        setup.network().scheduleInput(new SimTime(6), N4, new ClientCommand("b"));
        setup.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("n1 t=6 ClientRequest[sequence=1, command=a]", "n1 t=8 ClientQuery[sequence=2, key=x, mode=LOCAL]",
                "n1 t=10 ClientRequest[sequence=3, command=b]"), setup.requests());
        // An idle client sends an input at once.
        var idle = setup(4, reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, 5, 10), Map.of());
        idle.network().scheduleInput(new SimTime(3), N4, new ClientCommand("?y"));
        idle.network().runUntil(new SimTime(4), 1000);
        assertEquals(List.of("n1 t=4 ClientQuery[sequence=1, key=y, mode=LOCAL]"), idle.requests());
        // A write may not come twice, as input either.
        var twice = setup(4, reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, 5, 10, "a"), Map.of());
        twice.network().scheduleInput(new SimTime(2), N4, new ClientCommand("a"));
        assertThrows(IllegalArgumentException.class, () -> twice.network().runUntil(new SimTime(3), 1000));
    }

    private void validatesReadsAndWhichReplyAnswersThem() {
        var client = reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.READ_INDEX, 1, 5, "a", "?x", "?x", "b");
        assertEquals(List.of("a", "?x", "?x", "b"), client.operations());
        assertEquals(List.of("a", "b"), client.commands());
        assertEquals(ReadMode.READ_INDEX, client.readMode());
        assertEquals(ReadMode.READ_INDEX, client(RaftClient.Mode.EXACTLY_ONCE, 5, "a").readMode());
        for (String bad : List.of("?", "?x=1")) {
            assertThrows(IllegalArgumentException.class, () -> reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, 1, 5, bad));
        }
        assertThrows(NullPointerException.class, () -> new RaftClient(SERVERS, List.of("a"), RaftClient.Mode.EXACTLY_ONCE,
                null, 1, 5));
        // A query's answer to a write, or a write's answer to a read, is a server bug.
        var write = setup(4, client(RaftClient.Mode.EXACTLY_ONCE, 10, "a"), Map.of(
                N1, List.of(new Planned(2, N4, QueryReply.answer(1, null, 0, N1)))));
        assertThrows(IllegalArgumentException.class, () -> write.network().runUntil(new SimTime(4), 1000));
        var read = setup(4, reader(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, 1, 10, "?x"), Map.of(
                N1, List.of(new Planned(2, N4, applied(1, N1)))));
        assertThrows(IllegalArgumentException.class, () -> read.network().runUntil(new SimTime(4), 1000));
    }

    private void aWindowKeepsSeveralOutstandingEachRetriedOnItsOwn() {
        // A window of 3 sends a, b, and c at once. n1 applies b (t=3), which frees slot 2 for d, then a (t=5).
        // c's timer in slot 3 fires at t=6 and d's in slot 2 at t=8: each is retried on its own, with its number.
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).withWindow(3);
        var setup = setup(4, new RaftClient(SERVERS, List.of("a", "b", "c", "d"), policy), Map.of(
                N1, List.of(new Planned(2, N4, applied(2, N1)), new Planned(4, N4, applied(1, N1)))));
        setup.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
                "n1 t=2 ClientRequest[sequence=2, command=b, floor=1]",
                "n1 t=2 ClientRequest[sequence=3, command=c, floor=1]",
                "n1 t=4 ClientRequest[sequence=4, command=d, floor=1]",
                "n2 t=7 ClientRequest[sequence=3, command=c, floor=3]",
                "n2 t=9 ClientRequest[sequence=4, command=d, floor=3]"), setup.requests());
        assertEquals(List.of("t=3 CommandCompleted[command=b, attempts=1]", "t=5 CommandCompleted[command=a, attempts=1]"),
                setup.notes());
        assertEquals(List.of("t=1 start", "t=6 request-3", "t=8 request-2"), timers(setup));
    }

    private void theFloorIsTheLowestWriteWithoutASuccess() {
        // At least once: a times out at t=6 and goes out again as request 4 while request 1 has no success, so the
        // floor stays 1. Reads take no part. The late success for request 1 (t=7) completes a; b, retried at t=8 as
        // request 5, then sends the lowest number still without a success: its own first one, 3.
        var policy = ClientPolicy.of(RaftClient.Mode.AT_LEAST_ONCE, 1, 5).withWindow(2);
        var setup = setup(4, new RaftClient(SERVERS, List.of("a", "?x", "b"), policy), Map.of(
                N1, List.of(new Planned(2, N4, QueryReply.answer(2, null, 0, N1)), new Planned(6, N4, applied(1, N1)))));
        setup.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
                "n1 t=2 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
                "n1 t=4 ClientRequest[sequence=3, command=b, floor=1]",
                "n2 t=7 ClientRequest[sequence=4, command=a, floor=1]",
                "n2 t=9 ClientRequest[sequence=5, command=b, floor=3]"), setup.requests());
        assertEquals(List.of("t=3 QueryAnswered[key=x, value=null, index=0, mode=READ_INDEX, invokedAt=1, attempts=1]",
                "t=7 CommandCompleted[command=a, attempts=2]"), setup.notes());
        // A client with a window and no writes has no floor to send, and needs none.
        var reads = setup(4, new RaftClient(SERVERS, List.of("?x", "?y"),
                ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).withWindow(2)), Map.of());
        reads.network().runUntil(new SimTime(2), 1000);
        assertEquals(List.of("n1 t=2 ClientQuery[sequence=1, key=x, mode=READ_INDEX]",
                "n1 t=2 ClientQuery[sequence=2, key=y, mode=READ_INDEX]"), reads.requests());
        // A window of 1 sends no floor, as before ADR-0022.
        var one = setup(4, new RaftClient(SERVERS, List.of("a"), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5)),
                Map.of());
        one.network().runUntil(new SimTime(2), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]"), one.requests());
    }

    private void followerReadsStartAtHomeAndRetryLikeAnyRead() {
        // Home is n3. It refuses the first read with n2 as hint, so the client goes to n2, which also becomes its
        // leader guess for the write. The next read starts at home again; unanswered, it goes on to n1, and the
        // leader guess stays n2.
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).readingAt(N3);
        var setup = setup(4, new RaftClient(SERVERS, List.of("?x", "w", "?x", "v"), policy), Map.of(
                N3, List.of(new Planned(2, N4, QueryReply.refused(1, N2))),
                N2, List.of(new Planned(4, N4, QueryReply.answer(2, "1", 5, N2)), new Planned(6, N4, applied(3, N2))),
                N1, List.of(new Planned(13, N4, QueryReply.answer(5, "1", 6, null)))));
        setup.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("n1 t=13 ClientQuery[sequence=5, key=x, mode=FOLLOWER]",
                "n2 t=4 ClientQuery[sequence=2, key=x, mode=FOLLOWER]",
                "n2 t=6 ClientRequest[sequence=3, command=w]",
                "n2 t=15 ClientRequest[sequence=6, command=v]",
                "n3 t=2 ClientQuery[sequence=1, key=x, mode=FOLLOWER]",
                "n3 t=8 ClientQuery[sequence=4, key=x, mode=FOLLOWER]"), setup.requests());
        // An answer without a hint (its follower knew no leader) leaves the guess as it was.
        assertEquals(List.of("t=5 QueryAnswered[key=x, value=1, index=5, mode=FOLLOWER, invokedAt=1, attempts=2]",
                "t=7 CommandCompleted[command=w, attempts=1]",
                "t=14 QueryAnswered[key=x, value=1, index=6, mode=FOLLOWER, invokedAt=7, attempts=2]"), setup.notes());
        // A refusal without a hint sends the read on to the next server, n2, but says nothing about the leader:
        // the write still goes to the guess, n1.
        var unhinted = setup(4, new RaftClient(SERVERS, List.of("?x", "w"), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE,
                1, 5).readingAt(N1)), Map.of(N1, List.of(new Planned(2, N4, QueryReply.refused(1, null))),
                N2, List.of(new Planned(4, N4, QueryReply.answer(2, "1", 5, null)))));
        unhinted.network().runUntil(new SimTime(6), 1000);
        assertEquals(List.of("n1 t=2 ClientQuery[sequence=1, key=x, mode=FOLLOWER]",
                "n1 t=6 ClientRequest[sequence=3, command=w]",
                "n2 t=4 ClientQuery[sequence=2, key=x, mode=FOLLOWER]"), unhinted.requests());
        // A refusal's hint is a leader, so it moves the guess even when the answer that follows names none.
        var hinted = setup(4, new RaftClient(SERVERS, List.of("?x", "w"), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE,
                1, 5).readingAt(N3)), Map.of(N3, List.of(new Planned(2, N4, QueryReply.refused(1, N2))),
                N2, List.of(new Planned(4, N4, QueryReply.answer(2, "1", 5, null)))));
        hinted.network().runUntil(new SimTime(6), 1000);
        assertEquals(List.of("n2 t=4 ClientQuery[sequence=2, key=x, mode=FOLLOWER]",
                "n2 t=6 ClientRequest[sequence=3, command=w]",
                "n3 t=2 ClientQuery[sequence=1, key=x, mode=FOLLOWER]"), hinted.requests());
    }

    private void outcomesFollowEachOperation() {
        // At most once, one at a time: n1 refuses a (t=3, abandoned), n2 answers the read (t=5), and b goes unanswered
        // until its timer, still named request with a window of 1, fires at t=10 and abandons it.
        var client = new RaftClient(SERVERS, List.of("a", "?x", "b"), ClientPolicy.of(RaftClient.Mode.AT_MOST_ONCE, 1, 5));
        var setup = setup(4, client, Map.of(N1, List.of(new Planned(2, N4, refused(1, N2))),
                N2, List.of(new Planned(4, N4, QueryReply.answer(2, "7", 4, N2)))));
        assertEquals(List.of(RaftClient.Outcome.WAITING, RaftClient.Outcome.WAITING, RaftClient.Outcome.WAITING),
                List.of(client.outcome(0), client.outcome(1), client.outcome(2)));
        setup.network().runUntil(new SimTime(2), 1000);
        assertEquals(List.of(RaftClient.Outcome.OUTSTANDING, RaftClient.Outcome.WAITING, RaftClient.Outcome.WAITING),
                List.of(client.outcome(0), client.outcome(1), client.outcome(2)));
        setup.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of(RaftClient.Outcome.ABANDONED, RaftClient.Outcome.COMPLETED, RaftClient.Outcome.ABANDONED),
                List.of(client.outcome(0), client.outcome(1), client.outcome(2)));
        assertTrue(client.answer(0).isEmpty());
        assertEquals("7", client.answer(1).orElseThrow().value());
        assertEquals(4L, client.answer(1).orElseThrow().index());
        assertEquals(List.of("t=1 start", "t=10 request"), timers(setup));
        assertThrows(IllegalArgumentException.class, () -> client.outcome(-1));
        assertThrows(IllegalArgumentException.class, () -> client.outcome(3));
    }

    private void validatesItsPolicy() {
        var mode = RaftClient.Mode.EXACTLY_ONCE;
        var policy = ClientPolicy.of(mode, 1, 5);
        assertEquals(new ClientPolicy(mode, ReadMode.READ_INDEX, null, 1, 1, 5), policy);
        assertThrows(IllegalArgumentException.class, () -> policy.withWindow(0));
        assertThrows(IllegalArgumentException.class, () -> policy.withReads(ReadMode.FOLLOWER));
        assertThrows(IllegalArgumentException.class, () -> new ClientPolicy(mode, ReadMode.LOCAL, N1, 1, 1, 5));
        assertThrows(NullPointerException.class, () -> policy.readingAt(null));
        assertEquals(ReadMode.LOCAL, policy.readingAt(N2).withReads(ReadMode.LOCAL).readMode());
        assertEquals(null, policy.readingAt(N2).withReads(ReadMode.LOCAL).home());
        assertEquals(4, policy.readingAt(N2).withWindow(4).window());
        assertEquals(N2, policy.readingAt(N2).withWindow(4).home());
        // The home must be one of the client's servers.
        assertThrows(IllegalArgumentException.class, () -> new RaftClient(SERVERS, List.of("?x"), policy.readingAt(N5)));
        // Values that cannot carry a floor above their own number.
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(2, "a", 3));
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(2, "a", -1));
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N4, 2, 3));
        assertEquals("n4#2, floor=1", new RequestId(N4, 2, 1).toString());
        assertEquals(new RequestId(N4, 2), new RequestId(N4, 2, 1).identity());
        // The order agrees with equals: client, number, then floor, so a sorted set keeps two copies apart.
        assertEquals(2, new java.util.TreeSet<>(List.of(new RequestId(N4, 2, 1), new RequestId(N4, 2))).size());
        assertTrue(new RequestId(N4, 2, 1).compareTo(new RequestId(N4, 2)) > 0);
        assertTrue(new RequestId(N4, 2, 2).compareTo(new RequestId(N4, 3)) < 0);
        // ADR-0028: FIFO order needs retries that keep their numbers, so only an exactly-once client has it.
        assertTrue(policy.withFifo(true).fifo());
        assertThrows(IllegalArgumentException.class,
                () -> ClientPolicy.of(RaftClient.Mode.AT_LEAST_ONCE, 1, 5).withFifo(true));
        assertThrows(IllegalArgumentException.class,
                () -> ClientPolicy.of(RaftClient.Mode.AT_MOST_ONCE, 1, 5).withWindow(2).withFifo(true));
        assertThrows(IllegalArgumentException.class, () -> new ClientPolicy(RaftClient.Mode.AT_LEAST_ONCE,
                ReadMode.READ_INDEX, null, 2, 1, 5, null, true));
    }

    private void aFifoClientNamesItsOutstandingPreviousWrite() {
        // ADR-0028. a, the read, and b go out at t=1; b names a (request 1), which has no success; the read is
        // skipped. The read's answer (t=3) frees a slot for c, which names b (3). a succeeds at t=5. b times out
        // at t=6 and goes to n2 naming nobody, since a has succeeded; c times out at t=8 and still names b.
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).withWindow(3).withFifo(true);
        var setup = setup(4, new RaftClient(SERVERS, List.of("a", "?x", "b", "c"), policy), Map.of(
                N1, List.of(new Planned(2, N4, QueryReply.answer(2, null, 0, N1)), new Planned(4, N4, applied(1, N1)))));
        setup.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
                "n1 t=2 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
                "n1 t=2 ClientRequest[sequence=3, command=b, floor=1, after=1]",
                "n1 t=4 ClientRequest[sequence=4, command=c, floor=1, after=3]",
                "n2 t=7 ClientRequest[sequence=3, command=b, floor=3]",
                "n2 t=9 ClientRequest[sequence=4, command=c, floor=3, after=3]"), setup.requests());
        assertEquals(List.of("t=1 start", "t=6 request-3", "t=8 request-2"), timers(setup));
        assertEquals(List.of("t=3 QueryAnswered[key=x, value=null, index=0, mode=READ_INDEX, invokedAt=1, attempts=1]",
                "t=5 CommandCompleted[command=a, attempts=1]"), setup.notes());
        // Without FIFO order the same client names nothing.
        var plain = setup(4, new RaftClient(SERVERS, List.of("a", "?x", "b", "c"), policy.withFifo(false)), Map.of(
                N1, List.of(new Planned(2, N4, QueryReply.answer(2, null, 0, N1)), new Planned(4, N4, applied(1, N1)))));
        plain.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
                "n1 t=2 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
                "n1 t=2 ClientRequest[sequence=3, command=b, floor=1]",
                "n1 t=4 ClientRequest[sequence=4, command=c, floor=1]",
                "n2 t=7 ClientRequest[sequence=3, command=b, floor=3]",
                "n2 t=9 ClientRequest[sequence=4, command=c, floor=3]"), plain.requests());
    }

    private void aFifoClientWithAWindowOfOneSendsWhatAnyClientSends() {
        // ADR-0028: with one operation at a time, the previous write has always succeeded, so nothing is named.
        var traces = new ArrayList<List<String>>();
        for (boolean fifo : List.of(true, false)) {
            var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).withFifo(fifo);
            var setup = setup(4, new RaftClient(SERVERS, List.of("a", "b"), policy), Map.of(
                    N1, List.of(new Planned(2, N4, applied(1, N1)), new Planned(4, N4, applied(2, N1)))));
            setup.network().runUntil(new SimTime(12), 1000);
            assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a]",
                    "n1 t=4 ClientRequest[sequence=2, command=b]"), setup.requests());
            var trace = new ArrayList<String>();
            setup.network().trace().forEach(event -> trace.add(event.toString()));
            traces.add(trace);
        }
        assertEquals(traces.get(1), traces.get(0));
    }
}
