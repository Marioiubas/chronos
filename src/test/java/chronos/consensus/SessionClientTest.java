package chronos.consensus;

import chronos.consensus.RaftClientTest.Planned;
import chronos.consensus.RaftClientTest.Setup;
import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftClientTest.setup;
import static chronos.consensus.RaftClientTest.timers;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0023: one real RaftClient (n4) with a session policy against scripted servers n1 to n3. Latency 1. Since
 * ADR-0030 also with retried registrations and keep-alives.
 */
public final class SessionClientTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    private static final SessionPolicy STOP = new SessionPolicy(0, SessionPolicy.AfterExpiry.STOP);
    private static final SessionPolicy REREGISTER = new SessionPolicy(0, SessionPolicy.AfterExpiry.REREGISTER);

    public static List<TestCase> cases() {
        var suite = new SessionClientTest();
        return List.of(
                new TestCase("SessionClientTest.registersBeforeItsOperationsRetryingLikeAWrite", suite::registersBeforeItsOperationsRetryingLikeAWrite),
                new TestCase("SessionClientTest.keepAlivesGoOnlyWhenIdleAndMoveTheGuessWhenUnanswered", suite::keepAlivesGoOnlyWhenIdleAndMoveTheGuessWhenUnanswered),
                new TestCase("SessionClientTest.aStoppingClientAbandonsEverythingAfterAnExpiry", suite::aStoppingClientAbandonsEverythingAfterAnExpiry),
                new TestCase("SessionClientTest.aReregisteringClientResendsWithNewNumbersInItsNewSession", suite::aReregisteringClientResendsWithNewNumbersInItsNewSession),
                new TestCase("SessionClientTest.sessionPoliciesAndReservedCommands", suite::sessionPoliciesAndReservedCommands),
                new TestCase("SessionClientTest.aFifoClientRegisteringAgainResendsInIssueOrder", suite::aFifoClientRegisteringAgainResendsInIssueOrder),
                new TestCase("SessionClientTest.aFifoClientIgnoresASuccessFromItsOldSession", suite::aFifoClientIgnoresASuccessFromItsOldSession),
                new TestCase("SessionClientTest.anUnansweredKeepAliveHoldsTheFloor", suite::anUnansweredKeepAliveHoldsTheFloor),
                new TestCase("SessionClientTest.aKeepAliveRefusedWhereItWentReleasesTheFloor", suite::aKeepAliveRefusedWhereItWentReleasesTheFloor),
                new TestCase("SessionClientTest.aRetriedRegistrationKeepsItsNumber", suite::aRetriedRegistrationKeepsItsNumber),
                new TestCase("SessionClientTest.aRetriedClientRegisteringAgainTakesANewNumber", suite::aRetriedClientRegisteringAgainTakesANewNumber),
                new TestCase("SessionClientTest.aRetriedKeepAliveIsSentAgainUntilAnswered", suite::aRetriedKeepAliveIsSentAgainUntilAnswered),
                new TestCase("SessionClientTest.aRetriedKeepAlivesSuccessMakesItsLeaderTheGuess", suite::aRetriedKeepAlivesSuccessMakesItsLeaderTheGuess),
                new TestCase("SessionClientTest.aRetriedKeepAliveHoldsTheFloorUntilASuccess", suite::aRetriedKeepAliveHoldsTheFloorUntilASuccess),
                new TestCase("SessionClientTest.aRefusedRetriedKeepAliveStillHoldsTheFloor", suite::aRefusedRetriedKeepAliveStillHoldsTheFloor),
                new TestCase("SessionClientTest.anExpiredKeepAliveIsNotRetried", suite::anExpiredKeepAliveIsNotRetried),
                new TestCase("SessionClientTest.aRefusedRetriedKeepAliveGoesToTheHint", suite::aRefusedRetriedKeepAliveGoesToTheHint),
                new TestCase("SessionClientTest.theKeepAliveRetryTimerMovesOnFromWhereItWent", suite::theKeepAliveRetryTimerMovesOnFromWhereItWent)
        );
    }

    private static Map<NodeId, List<Planned>> plans(Object... nodesAndPlans) {
        var plans = new TreeMap<NodeId, List<Planned>>();
        for (int i = 0; i < nodesAndPlans.length; i += 2) {
            @SuppressWarnings("unchecked")
            var plan = (List<Planned>) nodesAndPlans[i + 1];
            plans.put((NodeId) nodesAndPlans[i], plan);
        }
        return plans;
    }

    private static RaftClient client(SessionPolicy session, int window, String... operations) {
        return new RaftClient(SERVERS, List.of(operations),
                ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10).withWindow(window).withSession(session));
    }

    /** ADR-0028: a registering client with FIFO order, or without it. */
    private static RaftClient fifoClient(boolean fifo, int window, String... operations) {
        return new RaftClient(SERVERS, List.of(operations), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withWindow(window).withSession(REREGISTER).withFifo(fifo));
    }

    private static Planned to4(long at, chronos.network.MessageBody body) {
        return new Planned(at, N4, body);
    }

    private static void run(Setup setup, long until) {
        setup.network().runUntil(new SimTime(until), 10_000);
    }

    private void registersBeforeItsOperationsRetryingLikeAWrite() {
        // n1 refuses the first attempt with n2 as the hint (t=3); n2 never answers, so the timer sends the third
        // attempt to n3 (t=13), which registers the client as session 7 (t=15). Only then does x=1 go out, in
        // session 7, to the leader that answered. A stale refusal of attempt 1 (t=6) and a late success of attempt
        // 2 (t=17) change nothing; x=3, handed over at t=5, waits behind x=1 and x=2.
        var client = client(STOP, 1, "x=1", "x=2");
        var setup = setup(4, client, plans(
                N1, List.of(to4(2, new RegisterReply(1, 0, N2)), to4(5, new RegisterReply(1, 0, N1))),
                N2, List.of(to4(16, new RegisterReply(2, 5, N2))),
                N3, List.of(to4(14, new RegisterReply(3, 7, N3)), to4(16, new ClientReply(4, true, N3)))));
        setup.network().scheduleInput(new SimTime(5), N4, new ClientCommand("x=3"));
        run(setup, 12);
        assertEquals(0, client.started());
        assertEquals(0L, client.session());
        run(setup, 19);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]", "n2 t=4 RegisterClient[sequence=2]",
                "n3 t=14 RegisterClient[sequence=3]",
                "n3 t=16 ClientRequest[sequence=4, command=x=1, session=7]",
                "n3 t=18 ClientRequest[sequence=5, command=x=2, session=7]"), setup.requests());
        assertEquals(List.of("t=15 SessionOpened[session=7, attempts=3]", "t=17 CommandCompleted[command=x=1, attempts=1]"),
                setup.notes());
        assertEquals(7L, client.session());
        assertEquals(List.of("t=1 start", "t=13 register"), timers(setup));
        // A refusal's hint is followed even when it is not the next server: n1 points to n3.
        var hinted = setup(4, client(STOP, 1, "x=1"), plans(N1, List.of(to4(2, new RegisterReply(1, 0, N3)))));
        run(hinted, 5);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]", "n3 t=4 RegisterClient[sequence=2]"),
                hinted.requests());
    }

    private void keepAlivesGoOnlyWhenIdleAndMoveTheGuessWhenUnanswered() {
        // Registered at t=3 with a keep-alive every 5 ticks. n1 answers the first keep-alive (t=8) but not the
        // second (t=13): at t=18 the next server, n2, becomes the guess. n2 refuses with n3 as the hint, so the
        // fourth goes to n3 (t=23).
        var idle = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP)));
        var setup = setup(4, idle, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, true, N1))),
                N2, List.of(to4(19, new ClientReply(4, false, N3)))));
        run(setup, 25);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n1 t=14 ClientRequest[sequence=3, command=keepalive, session=2]",
                "n2 t=19 ClientRequest[sequence=4, command=keepalive, session=2]",
                "n3 t=24 ClientRequest[sequence=5, command=keepalive, session=2]"), setup.requests());
        assertEquals(List.of("t=3 SessionOpened[session=2, attempts=1]"), setup.notes());
        // A refused keep-alive follows the hint, even past the next server: n1 refuses the first (t=8) with n3.
        var pointed = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP)));
        var pointedSetup = setup(4, pointed, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, false, N3)))));
        run(pointedSetup, 15);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n3 t=14 ClientRequest[sequence=3, command=keepalive, session=2]"), pointedSetup.requests());
        // While an operation is outstanding, the interval passes without a keep-alive: x=1 is out from t=3 to
        // t=10, so the timer at t=6 and t=9 sends nothing, and the one at t=12 does.
        var busy = new RaftClient(SERVERS, List.of("x=1"), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(3, SessionPolicy.AfterExpiry.STOP)));
        var busySetup = setup(4, busy, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, true, N1)))));
        run(busySetup, 13);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=4 ClientRequest[sequence=2, command=x=1, session=2]",
                "n1 t=13 ClientRequest[sequence=3, command=keepalive, session=2]"), busySetup.requests());
        assertEquals(List.of("t=1 start", "t=6 keepalive", "t=9 keepalive", "t=12 keepalive"), timers(busySetup));
        // An unanswered keep-alive moves the guess only if nothing moved it since: the keep-alive to n1 at t=13
        // goes unanswered, but x=1, handed over at t=14, is refused by n1 with n3 as the hint and succeeds there
        // (t=18). The keep-alive at t=23 goes to n3, not to the server after n1.
        var moved = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(10, SessionPolicy.AfterExpiry.STOP)));
        var movedSetup = setup(4, moved, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(15, new ClientReply(3, false, N3))),
                N3, List.of(to4(17, new ClientReply(3, true, N3)))));
        movedSetup.network().scheduleInput(new SimTime(14), N4, new ClientCommand("x=1"));
        run(movedSetup, 25);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=14 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n1 t=15 ClientRequest[sequence=3, command=x=1, session=2]",
                "n3 t=17 ClientRequest[sequence=3, command=x=1, session=2]",
                "n3 t=24 ClientRequest[sequence=4, command=keepalive, session=2]"), movedSetup.requests());
    }

    private void aStoppingClientAbandonsEverythingAfterAnExpiry() {
        // Session 4 opens at t=3; n1 answers x=1 that the session expired (t=5). The client gives up x=1, x=2,
        // and the read, and x=3, handed over at t=8, at once. Its retry timer no longer fires.
        var client = client(STOP, 1, "x=1", "x=2", "?x");
        var setup = setup(4, client, plans(
                N1, List.of(to4(2, new RegisterReply(1, 4, N1)), to4(4, ClientReply.sessionExpired(2, N1)))));
        setup.network().scheduleInput(new SimTime(8), N4, new ClientCommand("x=3"));
        run(setup, 30);
        assertEquals(List.of("t=3 SessionOpened[session=4, attempts=1]", "t=5 SessionLost[session=4]",
                "t=5 CommandAbandoned[command=x=1]", "t=5 CommandAbandoned[command=x=2]",
                "t=5 CommandAbandoned[command=?x]", "t=8 CommandAbandoned[command=x=3]"), setup.notes());
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]", "n1 t=4 ClientRequest[sequence=2, command=x=1, session=4]"),
                setup.requests());
        assertEquals(List.of("t=1 start"), timers(setup));
        assertTrue(client.stopped());
        assertEquals(0L, client.session());
        for (int position = 0; position < 4; position++) {
            assertEquals(RaftClient.Outcome.ABANDONED, client.outcome(position));
        }
    }

    private void aReregisteringClientResendsWithNewNumbersInItsNewSession() {
        // Session 3 opens at t=3, and x=1 and x=2 go out together. x=2 succeeds (t=5); x=1's answer says the
        // session expired (t=7). The client registers again; a refusal of x=1's old number while it does (t=8)
        // is ignored. Session 9 opens at t=9, and x=1 goes out again with a new number and floor. An expiry
        // answer about the old session (t=11) changes nothing.
        var client = client(REREGISTER, 2, "x=1", "x=2");
        var setup = setup(4, client, plans(
                N1, List.of(to4(4, new ClientReply(3, true, N1)), to4(2, new RegisterReply(1, 3, N1)),
                        to4(6, ClientReply.sessionExpired(2, N1)), to4(7, new ClientReply(2, false, N2)),
                        to4(8, new RegisterReply(4, 9, N1)), to4(10, new ClientReply(5, true, N1))),
                N2, List.of(to4(10, ClientReply.sessionExpired(3, N2)))));
        run(setup, 20);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=4 ClientRequest[sequence=2, command=x=1, session=3, floor=2]",
                "n1 t=4 ClientRequest[sequence=3, command=x=2, session=3, floor=2]",
                "n1 t=8 RegisterClient[sequence=4]",
                "n1 t=10 ClientRequest[sequence=5, command=x=1, session=9, floor=5]"), setup.requests());
        assertEquals(List.of("t=3 SessionOpened[session=3, attempts=1]", "t=5 CommandCompleted[command=x=2, attempts=1]",
                "t=7 SessionLost[session=3]", "t=9 SessionOpened[session=9, attempts=1]",
                "t=11 CommandCompleted[command=x=1, attempts=2]"), setup.notes());
        assertEquals(9L, client.session());
        assertFalse(client.stopped());
        assertEquals(List.of("t=1 start"), timers(setup));
    }

    private void sessionPoliciesAndReservedCommands() {
        assertEquals("reregister", SessionPolicy.AfterExpiry.REREGISTER.label());
        assertEquals(SessionPolicy.AfterExpiry.STOP, SessionPolicy.AfterExpiry.parse("stop"));
        assertThrows(IllegalArgumentException.class, () -> SessionPolicy.AfterExpiry.parse("crash"));
        assertThrows(IllegalArgumentException.class, () -> new SessionPolicy(-1, SessionPolicy.AfterExpiry.STOP));
        assertThrows(NullPointerException.class, () -> new SessionPolicy(5, null));
        // Every other change keeps the session policy.
        var policy = ClientPolicy.of(RaftClient.Mode.AT_LEAST_ONCE, 3, 20).withSession(STOP);
        assertEquals(STOP, policy.withWindow(4).withReads(ReadMode.LOCAL).readingAt(N2).session());
        assertEquals(null, ClientPolicy.of(RaftClient.Mode.AT_LEAST_ONCE, 3, 20).session());
        assertEquals(null, policy.withSession(null).session());
        // No client sends a server's command or a keep-alive of its own.
        for (String reserved : List.of(RaftNode.NOOP, RaftNode.CONFIG, RaftNode.REGISTER, RaftNode.KEEPALIVE)) {
            assertThrows(IllegalArgumentException.class, () -> client(null, 1, reserved));
            assertThrows(IllegalArgumentException.class, () -> client(null, 1, "x=1").requireNew(reserved));
        }
        assertThrows(IllegalArgumentException.class, () -> new SessionOpened(0, 1));
        assertThrows(IllegalArgumentException.class, () -> new SessionOpened(2, 0));
        assertThrows(IllegalArgumentException.class, () -> new SessionLost(0));
    }

    /** A client with a window of 2 and a keep-alive every 5 ticks, registered by n1 as session 2 at t=3. */
    private static RaftClient keepingAliveWithAWindow() {
        return keepingAliveWithAWindow(false);
    }

    /** The same, with retried session requests (ADR-0030) or without. */
    private static RaftClient keepingAliveWithAWindow(boolean retried) {
        return new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10).withWindow(2)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, retried)));
    }

    private void anUnansweredKeepAliveHoldsTheFloor() {
        // Corrected before v1.19 (ADR-0022, ADR-0023; Ongaro 2014, §6.3: the floor is the lowest number without a
        // response). Keep-alive 2 goes to n1 at t=8 (arrives t=9); x=1, handed over at t=9 before it is answered,
        // carries floor 2, not 3, so a leader that appends x=1 first cannot forget number 2 before the keep-alive
        // runs. n1's success for it arrives at t=10; x=2, handed over at t=11, carries floor 3.
        var setup = setup(4, keepingAliveWithAWindow(), plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, true, N1)))));
        setup.network().scheduleInput(new SimTime(9), N4, new ClientCommand("x=1"));
        setup.network().scheduleInput(new SimTime(11), N4, new ClientCommand("x=2"));
        run(setup, 13);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n1 t=10 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
                "n1 t=12 ClientRequest[sequence=4, command=x=2, session=2, floor=3]"), setup.requests());
    }

    private void aKeepAliveRefusedWhereItWentReleasesTheFloor() {
        // Corrected before v1.19. Keep-alive 2 goes to n1 at t=8; n1 refuses it with n2 as the hint (arrives t=10).
        // The server it went to appended nothing, and it is never sent again, so its number no longer holds the
        // floor: x=1, handed over at t=11, goes to n2 with floor 3.
        var setup = setup(4, keepingAliveWithAWindow(), plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, false, N2)))));
        setup.network().scheduleInput(new SimTime(11), N4, new ClientCommand("x=1"));
        run(setup, 13);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n2 t=12 ClientRequest[sequence=3, command=x=1, session=2, floor=3]"), setup.requests());
    }

    private void aRetriedRegistrationKeepsItsNumber() {
        // ADR-0030: the schedule of registersBeforeItsOperationsRetryingLikeAWrite, with retries. Every attempt carries
        // number 1: n1's refusal (t=3) sends it to n2, the timer (t=13) to n3, which registers it as session 7. A stale
        // refusal from n1 (t=6) and a late success from n2 (t=17) change nothing; x=1 goes out as number 2.
        var client = client(STOP.withRetries(true), 1, "x=1", "x=2");
        var setup = setup(4, client, plans(
                N1, List.of(to4(2, new RegisterReply(1, 0, N2)), to4(5, new RegisterReply(1, 0, N1))),
                N2, List.of(to4(16, new RegisterReply(1, 5, N2))),
                N3, List.of(to4(14, new RegisterReply(1, 7, N3)), to4(16, new ClientReply(2, true, N3)))));
        run(setup, 19);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]", "n2 t=4 RegisterClient[sequence=1]",
                "n3 t=14 RegisterClient[sequence=1]",
                "n3 t=16 ClientRequest[sequence=2, command=x=1, session=7]",
                "n3 t=18 ClientRequest[sequence=3, command=x=2, session=7]"), setup.requests());
        assertEquals(List.of("t=15 SessionOpened[session=7, attempts=3]", "t=17 CommandCompleted[command=x=1, attempts=1]"),
                setup.notes());
        assertEquals(7L, client.session());
    }

    private void aRetriedClientRegisteringAgainTakesANewNumber() {
        // ADR-0030, item 1: registering again after an expiry is a new registration. Session 3 opens at t=3; x=1 (2) is
        // answered that the session expired (t=5); the client registers again with number 3, the next one, not 1, and
        // resends x=1 as 4 in session 9 (t=7).
        var client = client(REREGISTER.withRetries(true), 1, "x=1");
        var setup = setup(4, client, plans(
                N1, List.of(to4(2, new RegisterReply(1, 3, N1)), to4(4, ClientReply.sessionExpired(2, N1)),
                        to4(6, new RegisterReply(3, 9, N1)))));
        run(setup, 9);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]", "n1 t=4 ClientRequest[sequence=2, command=x=1, session=3]",
                "n1 t=6 RegisterClient[sequence=3]", "n1 t=8 ClientRequest[sequence=4, command=x=1, session=9]"),
                setup.requests());
        assertEquals(List.of("t=3 SessionOpened[session=3, attempts=1]", "t=5 SessionLost[session=3]",
                "t=7 SessionOpened[session=9, attempts=1]"), setup.notes());
    }

    private void aRetriedKeepAliveIsSentAgainUntilAnswered() {
        // ADR-0030. Registered at t=3, a keep-alive every 5 ticks, a retry timeout of 10. Keep-alive 2 goes to n1 (t=8)
        // and is not answered: at t=18 the retry timer sends it again, with its number, to n2; the interval timer at t=13
        // and t=18 sends nothing new while it is outstanding. n1's late refusal (t=19) comes from where it no longer is,
        // and sends nothing. n2 refuses with n3 as the hint (t=20), so it goes to n3 at once, which answers (t=22). The
        // next interval (t=23) sends keep-alive 3 to n3, the leader that answered.
        var idle = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, true)));
        var setup = setup(4, idle, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(18, new ClientReply(2, false, N3))),
                N2, List.of(to4(19, new ClientReply(2, false, N3))),
                N3, List.of(to4(21, new ClientReply(2, true, N3)))));
        run(setup, 25);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n2 t=19 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n3 t=21 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n3 t=24 ClientRequest[sequence=3, command=keepalive, session=2]"), setup.requests());
        assertEquals(List.of("t=1 start", "t=8 keepalive", "t=13 keepalive", "t=18 keepalive-retry", "t=18 keepalive",
                "t=23 keepalive"), timers(setup));
    }

    private void aRetriedKeepAlivesSuccessMakesItsLeaderTheGuess() {
        // ADR-0030, item 5 (the audit's m1). Keep-alive 2 goes to n1 (t=8); the retry timer at t=18 sends it to n2,
        // which becomes the guess. n1's success arrives late (t=20): it ends the keep-alive and, as a write's success
        // does, makes n1, the leader that applied it, the guess, so the next interval (t=23) sends keep-alive 3 to n1,
        // not to n2.
        var idle = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, true)));
        var setup = setup(4, idle, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(19, new ClientReply(2, true, N1)))));
        run(setup, 25);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n1 t=24 ClientRequest[sequence=3, command=keepalive, session=2]",
                "n2 t=19 ClientRequest[sequence=2, command=keepalive, session=2]"), setup.requests());
    }

    private void aRetriedKeepAliveHoldsTheFloorUntilASuccess() {
        // ADR-0030: anUnansweredKeepAliveHoldsTheFloor with retries gives the same requests: x=1 carries floor 2 while
        // keep-alive 2 is unanswered, and x=2 floor 3 once n1's success has arrived (t=10).
        var setup = setup(4, keepingAliveWithAWindow(true), plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, true, N1)))));
        setup.network().scheduleInput(new SimTime(9), N4, new ClientCommand("x=1"));
        setup.network().scheduleInput(new SimTime(11), N4, new ClientCommand("x=2"));
        run(setup, 13);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n1 t=10 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
                "n1 t=12 ClientRequest[sequence=4, command=x=2, session=2, floor=3]"), setup.requests());
    }

    private void aRefusedRetriedKeepAliveStillHoldsTheFloor() {
        // ADR-0030, the schedule of aKeepAliveRefusedWhereItWentReleasesTheFloor with retries. n1 refuses keep-alive 2
        // with n2 as the hint (t=10); retried, it goes to n2 at once (t=11) and may still be appended, so its number
        // still holds the floor: x=1, handed over at t=11, goes to n2 with floor 2.
        var setup = setup(4, keepingAliveWithAWindow(true), plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, false, N2)))));
        setup.network().scheduleInput(new SimTime(11), N4, new ClientCommand("x=1"));
        run(setup, 13);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n2 t=11 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n2 t=12 ClientRequest[sequence=3, command=x=1, session=2, floor=2]"), setup.requests());
    }

    private void aRefusedRetriedKeepAliveGoesToTheHint() {
        // ADR-0030 item 5: a refusal from where it went sends it again at once to the hint. n1 refuses keep-alive 2 with
        // n3 as the hint (arrives t=10), not n2, the server after n1, so it goes to n3 (t=11), which answers (t=12); the
        // retry timer, due at t=18, is cancelled, and the next interval (t=13) sends keep-alive 3 to n3.
        var idle = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, true)));
        var setup = setup(4, idle, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, new ClientReply(2, false, N3))),
                N3, List.of(to4(11, new ClientReply(2, true, N3)))));
        run(setup, 15);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n3 t=11 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n3 t=14 ClientRequest[sequence=3, command=keepalive, session=2]"), setup.requests());
        assertEquals(List.of("t=1 start", "t=8 keepalive", "t=13 keepalive"), timers(setup));
    }

    private void theKeepAliveRetryTimerMovesOnFromWhereItWent() {
        // ADR-0030 item 5, like an exactly-once write (ADR-0016): the timer sends the keep-alive to the server after the
        // one it went to. Keep-alive 2 goes to n1 (t=9), which never answers it. x=1, handed over at t=9, goes to n1 with
        // floor 2 (t=10); n1 refuses it with n3 as the hint (t=11), so it goes to n3 (t=12), which applies it (t=13) and
        // becomes the guess. At t=18 the keep-alive's timer sends it to n2, the server after n1, not after n3. (The
        // requests are listed server by server.)
        var setup = setup(4, keepingAliveWithAWindow(true), plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(10, new ClientReply(3, false, N3))),
                N3, List.of(to4(12, new ClientReply(3, true, N3)))));
        setup.network().scheduleInput(new SimTime(9), N4, new ClientCommand("x=1"));
        run(setup, 20);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n1 t=10 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
                "n2 t=19 ClientRequest[sequence=2, command=keepalive, session=2]",
                "n3 t=12 ClientRequest[sequence=3, command=x=1, session=2, floor=2]"), setup.requests());
    }

    private void anExpiredKeepAliveIsNotRetried() {
        // ADR-0030. Keep-alive 2 goes to n1 at t=8; n1 answers that the session expired (t=10). The client stops, and
        // the keep-alive's retry timer, due at t=18, never fires.
        var client = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, true)));
        var setup = setup(4, client, plans(
                N1, List.of(to4(2, new RegisterReply(1, 2, N1)), to4(9, ClientReply.sessionExpired(2, N1)))));
        run(setup, 30);
        assertEquals(List.of("t=3 SessionOpened[session=2, attempts=1]", "t=10 SessionLost[session=2]"), setup.notes());
        assertEquals(List.of("t=1 start", "t=8 keepalive"), timers(setup));
        assertTrue(client.stopped());
    }

    /** Session 3 at t=3, a succeeds at t=5, the session expires at t=7, and session 9 opens at t=9. */
    private static Map<NodeId, List<Planned>> expiringAfterTheFirstWrite() {
        return plans(N1, List.of(to4(2, new RegisterReply(1, 3, N1)), to4(4, new ClientReply(2, true, N1)),
                to4(6, ClientReply.sessionExpired(3, N1)), to4(8, new RegisterReply(6, 9, N1)),
                to4(10, new ClientReply(7, true, N1)), to4(10, new ClientReply(8, true, N1)),
                to4(10, new ClientReply(9, true, N1))));
    }

    private void aFifoClientRegisteringAgainResendsInIssueOrder() {
        // ADR-0028. a, b, and c go out in slots 1 to 3 (t=3); a succeeds at t=5, so d takes slot 1 and names c.
        // The slots now hold d, b, c; the client issued b, c, d. After the expiry (t=7) and session 9 (t=9) it
        // resends in issue order with new numbers, each naming its predecessor's new number.
        var setup = setup(4, fifoClient(true, 3, "a", "b", "c", "d"), expiringAfterTheFirstWrite());
        run(setup, 20);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=4 ClientRequest[sequence=2, command=a, session=3, floor=2]",
                "n1 t=4 ClientRequest[sequence=3, command=b, session=3, floor=2, after=2]",
                "n1 t=4 ClientRequest[sequence=4, command=c, session=3, floor=2, after=3]",
                "n1 t=6 ClientRequest[sequence=5, command=d, session=3, floor=3, after=4]",
                "n1 t=8 RegisterClient[sequence=6]",
                "n1 t=10 ClientRequest[sequence=7, command=b, session=9, floor=7]",
                "n1 t=10 ClientRequest[sequence=8, command=c, session=9, floor=7, after=7]",
                "n1 t=10 ClientRequest[sequence=9, command=d, session=9, floor=7, after=8]"), setup.requests());
        assertEquals(List.of("t=3 SessionOpened[session=3, attempts=1]", "t=5 CommandCompleted[command=a, attempts=1]",
                "t=7 SessionLost[session=3]", "t=9 SessionOpened[session=9, attempts=1]",
                "t=11 CommandCompleted[command=b, attempts=2]", "t=11 CommandCompleted[command=c, attempts=2]",
                "t=11 CommandCompleted[command=d, attempts=2]"), setup.notes());
        assertEquals(List.of("t=1 start"), timers(setup));
        // Without FIFO order the client resends in slot order, as before: d, then b and c.
        var plain = setup(4, fifoClient(false, 3, "a", "b", "c", "d"), expiringAfterTheFirstWrite());
        run(plain, 20);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=4 ClientRequest[sequence=2, command=a, session=3, floor=2]",
                "n1 t=4 ClientRequest[sequence=3, command=b, session=3, floor=2]",
                "n1 t=4 ClientRequest[sequence=4, command=c, session=3, floor=2]",
                "n1 t=6 ClientRequest[sequence=5, command=d, session=3, floor=3]",
                "n1 t=8 RegisterClient[sequence=6]",
                "n1 t=10 ClientRequest[sequence=7, command=d, session=9, floor=7]",
                "n1 t=10 ClientRequest[sequence=8, command=b, session=9, floor=7]",
                "n1 t=10 ClientRequest[sequence=9, command=c, session=9, floor=7]"), plain.requests());
    }

    /** Session 3 expires at once; session 9 opens at t=7; the old success for x=1 (2) arrives at t=9. */
    private static Map<NodeId, List<Planned>> lateOldSuccess() {
        return plans(N1, List.of(to4(2, new RegisterReply(1, 3, N1)), to4(4, ClientReply.sessionExpired(3, N1)),
                to4(6, new RegisterReply(4, 9, N1)), to4(8, new ClientReply(2, true, N1)),
                to4(9, new ClientReply(6, false, N1)), to4(11, new ClientReply(5, true, N1)),
                to4(12, new ClientReply(6, true, N1))));
    }

    private void aFifoClientIgnoresASuccessFromItsOldSession() {
        // ADR-0028. x=1 (2) and x=2 (3, naming 2) go out in session 3 (t=3); x=2's answer says it expired (t=5).
        // In session 9 (t=7) x=1 goes out as 5 and x=2 as 6, naming 5. The success for x=1's old number arrives at
        // t=9: x=1 was resent in session 9 and completes only there (t=12), so x=2's next copy, after n1 refuses 6
        // (t=10), still names 5.
        var setup = setup(4, fifoClient(true, 2, "x=1", "x=2"), lateOldSuccess());
        run(setup, 20);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=4 ClientRequest[sequence=2, command=x=1, session=3, floor=2]",
                "n1 t=4 ClientRequest[sequence=3, command=x=2, session=3, floor=2, after=2]",
                "n1 t=6 RegisterClient[sequence=4]",
                "n1 t=8 ClientRequest[sequence=5, command=x=1, session=9, floor=5]",
                "n1 t=8 ClientRequest[sequence=6, command=x=2, session=9, floor=5, after=5]",
                "n1 t=11 ClientRequest[sequence=6, command=x=2, session=9, floor=5, after=5]"), setup.requests());
        assertEquals(List.of("t=3 SessionOpened[session=3, attempts=1]", "t=5 SessionLost[session=3]",
                "t=7 SessionOpened[session=9, attempts=1]", "t=12 CommandCompleted[command=x=1, attempts=2]",
                "t=13 CommandCompleted[command=x=2, attempts=3]"), setup.notes());
        assertEquals(List.of("t=1 start"), timers(setup));
        // Without FIFO order the old success completes x=1 at t=9, as before ADR-0028.
        var plain = setup(4, fifoClient(false, 2, "x=1", "x=2"), lateOldSuccess());
        run(plain, 20);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=4 ClientRequest[sequence=2, command=x=1, session=3, floor=2]",
                "n1 t=4 ClientRequest[sequence=3, command=x=2, session=3, floor=2]",
                "n1 t=6 RegisterClient[sequence=4]",
                "n1 t=8 ClientRequest[sequence=5, command=x=1, session=9, floor=5]",
                "n1 t=8 ClientRequest[sequence=6, command=x=2, session=9, floor=5]",
                "n1 t=11 ClientRequest[sequence=6, command=x=2, session=9, floor=5]"), plain.requests());
        assertEquals(List.of("t=3 SessionOpened[session=3, attempts=1]", "t=5 SessionLost[session=3]",
                "t=7 SessionOpened[session=9, attempts=1]", "t=9 CommandCompleted[command=x=1, attempts=2]",
                "t=13 CommandCompleted[command=x=2, attempts=3]"), plain.notes());
    }
}
