package chronos.visualization;

import chronos.consensus.RaftClient;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceFormat;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** ADR-0022: clients in the lab setup, its scripts, the session, and the read model; ADR-0023: their sessions. */
public final class LabClientsTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N6 = new NodeId(6);
    private static final NodeId N7 = new NodeId(7);
    /** Two clients after five servers, reading at followers, each with two operations in flight. */
    private static final LabSetup SETUP = LabSetup.DEFAULT.withClients(2, ReadMode.FOLLOWER, 2);

    public static List<TestCase> cases() {
        var suite = new LabClientsTest();
        return List.of(
                new TestCase("LabClientsTest.setupNumbersClientsAfterTheServers", suite::setupNumbersClientsAfterTheServers),
                new TestCase("LabClientsTest.scriptHeaderCarriesTheClients", suite::scriptHeaderCarriesTheClients),
                new TestCase("LabClientsTest.sessionHandsClientsOperationsAndRefusesWhatCannotBe", suite::sessionHandsClientsOperationsAndRefusesWhatCannotBe),
                new TestCase("LabClientsTest.viewShowsWhatBecameOfEachOperation", suite::viewShowsWhatBecameOfEachOperation),
                new TestCase("LabClientsTest.withATimeoutClientsRegisterAndStopOnceTheirSessionExpires", suite::withATimeoutClientsRegisterAndStopOnceTheirSessionExpires),
                new TestCase("LabClientsTest.aFifoClientsSecondWriteWaitsForItsLostFirst", suite::aFifoClientsSecondWriteWaitsForItsLostFirst),
                new TestCase("LabClientsTest.serializableClientsReadAtTheirHomesAtOnce", suite::serializableClientsReadAtTheirHomesAtOnce)
        );
    }

    private void setupNumbersClientsAfterTheServers() {
        assertEquals(List.of(N6, N7), SETUP.clientNodes());
        assertEquals(5, SETUP.servers().size());
        assertEquals(7, SETUP.topology().nodes().size());
        // Client i reads at server i; exactly once, with the maximum election timeout and the window.
        assertEquals(N1, SETUP.policy(1).home());
        assertEquals(N2, SETUP.policy(2).home());
        assertEquals(RaftClient.Mode.EXACTLY_ONCE, SETUP.policy(1).mode());
        assertEquals(40L, SETUP.policy(1).timeout());
        assertEquals(2, SETUP.policy(2).window());
        assertThrows(IllegalArgumentException.class, () -> SETUP.policy(3));
        assertEquals(null, LabSetup.DEFAULT.withClients(1, ReadMode.LOCAL, 1).policy(1).home());
        // Every other change keeps the clients, their reads, and their window.
        for (LabSetup changed : List.of(SETUP.with(new chronos.network.NetworkConditions(7, 1, 0)), SETUP.withPreVote(true),
                SETUP.withCheckQuorum(true), SETUP.withVoteLease(true), SETUP.withSnapshotThreshold(8))) {
            assertEquals(List.of(2, 2), List.of(changed.clients(), changed.window()));
            assertEquals(ReadMode.FOLLOWER, changed.reads());
        }
        // On another cluster the clients, their reads, and their window stay.
        assertEquals(SETUP.withClients(2, ReadMode.FOLLOWER, 2), SETUP.on(5, 2, SETUP.config(), SETUP.conditions()));
        assertEquals(List.of(new NodeId(4), new NodeId(5)), SETUP.on(3, 1, SETUP.config(), SETUP.conditions()).clientNodes());
        // Without clients nothing changes, and a read mode or a window needs clients.
        assertEquals(0, LabSetup.DEFAULT.clients());
        assertEquals(List.of(), LabSetup.DEFAULT.clientNodes());
        assertThrows(IllegalArgumentException.class, () -> LabSetup.DEFAULT.withClients(0, ReadMode.FOLLOWER, 1));
        assertThrows(IllegalArgumentException.class, () -> LabSetup.DEFAULT.withClients(0, ReadMode.READ_INDEX, 2));
        assertThrows(IllegalArgumentException.class, () -> LabSetup.DEFAULT.withClients(-1, ReadMode.READ_INDEX, 1));
        assertThrows(IllegalArgumentException.class, () -> LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 0));
        assertThrows(NullPointerException.class, () -> LabSetup.DEFAULT.withClients(1, null, 1));
    }

    private void scriptHeaderCarriesTheClients() {
        var script = new LabScript(SETUP, List.of(new LabAction.Command(new SimTime(50), N7, "?x"),
                new LabAction.Crash(new SimTime(60), new NodeId(3))), new SimTime(80));
        String text = script.format();
        assertEquals("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0"
                + " clients=2 reads=follower window=2", text.lines().findFirst().orElseThrow());
        assertEquals(script, LabScript.parse(text));
        // The defaults print nothing: read-index reads and a window of 1.
        assertEquals("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 clients=1",
                LabScript.header(LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 1)));
        // The smallest cluster counts servers only: a client is named after however many there are.
        assertEquals(3, script.minimumNodes());
        String header = "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";
        for (String bad : List.of(header + " reads=follower\nt=10 end\n", header + " window=2\nt=10 end\n",
                header + " clients=2\nt=5 command n8 x=1\nt=10 end\n", header + " clients=1 reads=sideways\nt=10 end\n")) {
            assertThrows(IllegalArgumentException.class, () -> LabScript.parse(bad));
        }
    }

    private void sessionHandsClientsOperationsAndRefusesWhatCannotBe() {
        // n1 leads from t=41. n6 writes x=1 at t=50 (done at t=58); n7 reads x at its home n2 at t=60, which asks
        // n1 for a read index and answers 1 at index 2 (t=72).
        var session = new LabSession(SETUP);
        session.advanceTo(new SimTime(50));
        session.command(N6, "x=1");
        session.advanceTo(new SimTime(60));
        session.command(N7, "?x");
        // What the network or a client would fail on is refused, and not recorded.
        assertThrows(IllegalArgumentException.class, () -> session.command(N1, "?x"));
        assertThrows(IllegalArgumentException.class, () -> session.command(N6, "x=1"));
        assertThrows(IllegalArgumentException.class, () -> session.command(N6, "?x=1"));
        assertThrows(IllegalStateException.class, () -> session.crash(N6));
        assertThrows(IllegalArgumentException.class, () -> session.transfer(N1, N6));
        assertThrows(IllegalArgumentException.class, () -> session.transfer(N6, N1));
        // ADR-0033: nor does a client choose a target.
        var refused = assertThrows(IllegalArgumentException.class, () -> session.autoTransfer(N6));
        assertEquals("Only servers transfer leadership, not a client", refused.getMessage());
        assertEquals(2, session.actions().size());
        assertFalse(session.failed());
        session.advanceTo(new SimTime(80));
        ClusterView view = session.view();
        assertEquals(List.of(new ClientView.Operation("x=1", ClientView.Status.DONE, null)), view.client(N6).operations());
        assertEquals(List.of(new ClientView.Operation("?x", ClientView.Status.DONE, "1 @2")), view.client(N7).operations());
        assertEquals(N2, view.client(N7).home());
        assertTrue(view.isServer(N1));
        assertFalse(view.isServer(N6));
        assertThrows(IllegalArgumentException.class, () -> view.client(N1));
        // A partition may cut a client off; the script replays to the same view and trace.
        session.partition(List.of(N2, N7));
        session.advanceTo(new SimTime(100));
        var replayed = LabSession.replay(session.script());
        assertEquals(session.view(), replayed.view());
        assertEquals(session.cluster().network().trace(), replayed.cluster().network().trace());
    }

    private void viewShowsWhatBecameOfEachOperation() {
        // A window of 2: of three writes handed at once, two go out and the third waits.
        var session = new LabSession(SETUP);
        session.advanceTo(new SimTime(50));
        for (String write : List.of("x=1", "x=2", "x=3")) {
            session.command(N6, write);
        }
        assertEquals(List.of(ClientView.Status.OUTSTANDING, ClientView.Status.OUTSTANDING, ClientView.Status.WAITING),
                session.view().client(N6).operations().stream().map(ClientView.Operation::status).toList());
        assertEquals(0L, session.view().client(N6).finished());
        session.advanceTo(new SimTime(100));
        assertEquals(3L, session.view().client(N6).finished());
        // A read's answer shows its value at its index, and - for a key never set.
        assertEquals("1 @3", ClusterView.answerText(new chronos.consensus.QueryAnswered("x", "1", 3, ReadMode.FOLLOWER, 1, 1)));
        assertEquals("- @0", ClusterView.answerText(new chronos.consensus.QueryAnswered("x", null, 0, ReadMode.FOLLOWER, 1, 1)));
        // Finished counts what ended either way: completed or abandoned.
        assertEquals(2L, new ClientView(N6, ReadMode.READ_INDEX, null, 1, List.of(
                new ClientView.Operation("x=1", ClientView.Status.DONE, null),
                new ClientView.Operation("x=2", ClientView.Status.ABANDONED, null),
                new ClientView.Operation("x=3", ClientView.Status.OUTSTANDING, null))).finished());
        // A view's values hold together.
        assertThrows(IllegalArgumentException.class, () -> new ClientView.Operation("x=1", ClientView.Status.DONE, "1 @2"));
        assertThrows(IllegalArgumentException.class, () -> new ClientView.Operation("?x", ClientView.Status.OUTSTANDING, "1 @2"));
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.FOLLOWER, null, 1, List.of()));
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.LOCAL, N1, 1, List.of()));
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.LOCAL, null, 0, List.of()));
        // Without clients a view has none.
        assertEquals(List.of(), new LabSession(LabSetup.DEFAULT).view().clients());
    }

    private void withATimeoutClientsRegisterAndStopOnceTheirSessionExpires() {
        // ADR-0023: with a timeout, lab clients register, keep alive every half timeout, and stop on an expiry.
        var setup = LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 1).withSessionTimeout(40);
        assertEquals(new chronos.consensus.SessionPolicy(20, chronos.consensus.SessionPolicy.AfterExpiry.STOP),
                setup.policy(1).session());
        assertEquals(null, LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 1).policy(1).session());
        assertEquals(0L, setup.withSessionTimeout(1).policy(1).session().keepAlive());
        for (LabSetup changed : List.of(setup.with(new chronos.network.NetworkConditions(7, 1, 0)), setup.withPreVote(true),
                setup.withCheckQuorum(true), setup.withVoteLease(true), setup.withSnapshotThreshold(8),
                setup.withClients(2, ReadMode.LOCAL, 2))) {
            assertEquals(40L, changed.config().sessionTimeout());
        }
        // The header names the timeout before the clients; scripts without it keep none.
        String header = "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";
        assertEquals(header + " expiry=40 clients=1", LabScript.header(setup));
        assertEquals(setup, LabScript.parse(header + " expiry=40 clients=1\nt=10 end\n").setup());
        assertEquals(0L, LabScript.parse(header + " clients=1\nt=10 end\n").setup().config().sessionTimeout());
        for (String bad : List.of(header + " expiry=-1\nt=10 end\n", header + " expiry=soon\nt=10 end\n",
                header + " expiry=40 expiry=40\nt=10 end\n")) {
            assertThrows(IllegalArgumentException.class, () -> LabScript.parse(bad));
        }
        // ADR-0030: the header names a bound after the timeout; a bound needs clients and a timeout, since only lab
        // clients register, and only with one.
        var bounded = setup.withClients(2, ReadMode.READ_INDEX, 1).withMaxSessions(2);
        assertEquals(header + " expiry=40 maxsessions=2 clients=2", LabScript.header(bounded));
        assertEquals(bounded, LabScript.parse(header + " expiry=40 maxsessions=2 clients=2\nt=10 end\n").setup());
        for (String refused : List.of(header + " maxsessions=2 clients=2\nt=10 end\n", header + " expiry=40 maxsessions=2\nt=10 end\n")) {
            assertEquals("Line 1: maxsessions=2 needs clients and expiry=T in the lab: only lab clients register, and only with a"
                    + " session timeout (ADR-0023, ADR-0030)",
                    assertThrows(IllegalArgumentException.class, () -> LabScript.parse(refused)).getMessage());
        }
        assertThrows(IllegalArgumentException.class, () -> bounded.withSessionTimeout(0));
        assertEquals(0, LabScript.parse(header + " expiry=40 clients=1\nt=10 end\n").setup().config().maxSessions());
        // Under a bound of one, the second client's registration evicts the first's session; a script recorded from
        // the session replays to the same view and trace, evictions included.
        var crowded = new LabSession(setup.withClients(2, ReadMode.READ_INDEX, 1).withMaxSessions(1));
        crowded.advanceTo(new SimTime(120));
        assertTrue(crowded.cluster().network().trace().stream().anyMatch(event -> event instanceof
                chronos.network.TraceEvent.Observed(var time, var node, chronos.consensus.SessionExpired expired)
                && expired.evicted()));
        var replayedCrowd = LabSession.replay(crowded.script());
        assertEquals(crowded.view(), replayedCrowd.view());
        assertEquals(crowded.cluster().network().trace(), replayedCrowd.cluster().network().trace());
        // n6 registers once n1 leads (session 2, t=41) and writes x=1. Cut off from t=70, it keeps alive in vain;
        // with nobody else writing, the log's time stands still, so its session lives on until the heal. Its
        // first keep-alive after it (time 183) finds the session idle since 62 and expires it: n6 stops, and gives
        // up x=2 when handed it.
        var session = new LabSession(setup);
        session.advanceTo(new SimTime(60));
        assertEquals("2", session.view().client(N6).sessionText());
        session.command(N6, "x=1");
        session.advanceTo(new SimTime(70));
        session.partition(List.of(N6));
        session.advanceTo(new SimTime(160));
        assertEquals("2", session.view().client(N6).sessionText());
        session.heal();
        session.advanceTo(new SimTime(200));
        ClientView stopped = session.view().client(N6);
        assertTrue(stopped.registers() && stopped.stopped());
        assertEquals("expired", stopped.sessionText());
        session.command(N6, "x=2");
        assertEquals(List.of(ClientView.Status.DONE, ClientView.Status.ABANDONED),
                session.view().client(N6).operations().stream().map(ClientView.Operation::status).toList());
        assertEquals(session.view(), LabSession.replay(session.script()).view());
        // Before registering a client has no session; one that never registers shows none at all.
        assertEquals("none", new LabSession(setup).view().client(N6).sessionText());
        assertEquals("-", new LabSession(SETUP).view().client(N6).sessionText());
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.LOCAL, null, 1, List.of(), false, 3,
                false));
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.LOCAL, null, 1, List.of(), false, 0,
                true));
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.LOCAL, null, 1, List.of(), true, 3,
                true));
        assertThrows(IllegalArgumentException.class, () -> new ClientView(N6, ReadMode.LOCAL, null, 1, List.of(), true, -1,
                false));
    }

    private void aFifoClientsSecondWriteWaitsForItsLostFirst() {
        // ADR-0028, the walkthrough's FIFO step at fixed ticks. n6 writes x=2 (done at t=68). At t=90 it writes y=1 and
        // is cut off at once, so y=1 is dropped at delivery (t=92). Healed at t=93, it writes y=2, which names y=1
        // (number 2, still without a success): n1 holds y=2 at t=95. y=1's timer (40 ticks) sends it to n2, which
        // refuses with n1 as hint; it reaches n1 at t=136, which appends y=1 at 3 and the held y=2 at 4 behind it.
        String text = """
                # chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 clients=2 window=4 fifo=on
                t=60 command n6 x=2
                t=90 command n6 y=1
                t=90 partition n6
                t=93 heal
                t=93 command n6 y=2
                t=160 end
                """;
        var script = LabScript.parse(text);
        assertEquals(text, script.format());
        assertTrue(script.setup().fifo());
        assertTrue(script.setup().policy(1).fifo());
        var session = LabSession.replay(script);
        var lines = session.cluster().network().trace().stream().map(TraceFormat::line).toList();
        assertTrue(lines.contains("t=92 DROPPED #107 n6->n1 ClientRequest[sequence=2, command=y=1, floor=2] partitioned"));
        assertEquals(List.of("t=95 NOTE n1 RequestHeld[request=n6#3, floor=2, after=2]"),
                lines.stream().filter(line -> line.contains("RequestHeld")).toList());
        assertEquals(List.of("t=136 NOTE n1 EntryAppended[index=3, term=1, command=y=1]",
                "t=136 NOTE n1 EntryAppended[index=4, term=1, command=y=2]"),
                lines.stream().filter(line -> line.startsWith("t=136 NOTE n1 EntryAppended")).toList());
        assertEquals(List.of("t=68 NOTE n6 CommandCompleted[command=x=2, attempts=1]",
                "t=142 NOTE n6 CommandCompleted[command=y=1, attempts=3]",
                "t=142 NOTE n6 CommandCompleted[command=y=2, attempts=3]"),
                lines.stream().filter(line -> line.contains("CommandCompleted")).toList());
        assertEquals(List.of(), session.cluster().violations());
        // The event log shows the hold while it is recent.
        assertTrue(LabSession.replay(new LabScript(script.setup(), script.actions(), new SimTime(97))).view()
                .recentEvents().contains("t=95 NOTE n1 RequestHeld[request=n6#3, floor=2, after=2]"));
        // Every copy of a setup keeps FIFO order, and every client's policy has it; it needs clients.
        var ordered = SETUP.withFifo(true);
        for (LabSetup changed : List.of(ordered.with(new chronos.network.NetworkConditions(7, 1, 0)),
                ordered.withPreVote(true), ordered.withCheckQuorum(true), ordered.withVoteLease(true).withLeaseBound(1100),
                ordered.withSnapshotThreshold(8), ordered.withSessionTimeout(40), ordered.withClients(1, ReadMode.LOCAL, 2),
                ordered.on(3, 1, ordered.config(), ordered.conditions()), ordered.withSpares(1))) {
            assertTrue(changed.fifo());
            assertTrue(changed.policy(1).fifo());
        }
        assertTrue(ordered.policy(2).fifo());
        assertEquals(N2, ordered.policy(2).home());
        assertFalse(SETUP.fifo() || SETUP.policy(1).fifo());
        assertEquals(SETUP, ordered.withFifo(false));
        assertThrows(IllegalArgumentException.class, () -> LabSetup.DEFAULT.withFifo(true));
        assertThrows(IllegalArgumentException.class, () -> ordered.withClients(0, ReadMode.READ_INDEX, 1));
        // FIFO order and read batching (ADR-0027) survive each other's copies, in either order, and the header.
        var both = LabSetup.DEFAULT.withClients(2, ReadMode.READ_INDEX, 4).withFifo(true).withBatchReads(true);
        assertTrue(both.fifo());
        assertTrue(both.config().batchReads());
        assertEquals(both, LabSetup.DEFAULT.withBatchReads(true).withClients(2, ReadMode.READ_INDEX, 4).withFifo(true));
        assertEquals(both, LabScript.parse(new LabScript(both, List.of(), new SimTime(9)).format()).setup());
    }

    private void serializableClientsReadAtTheirHomesAtOnce() {
        // ADR-0035: three serializable clients, n6, n7, n8, read at n1, n2, n3, as follower readers would. n1 leads
        // from t=27 and heartbeats every 8 ticks (51, 59, ...). n6's write x=1, handed at t=50, reaches n1 at t=52,
        // which appends it and commits it at t=56 (done at n6 at t=58); its heartbeat at t=59 tells the followers at
        // t=61. n7's read at t=70 reaches its home n2 at t=72, which answers at once from its own state, x=1 at index 2
        // (at n7 at t=74), and asks nobody: no read-index request is sent.
        var setup = LabSetup.DEFAULT.withClients(3, ReadMode.SERIALIZABLE, 1);
        assertEquals(List.of(N1, N2, new NodeId(3)), List.of(setup.policy(1).home(), setup.policy(2).home(),
                setup.policy(3).home()));
        assertEquals(ReadMode.SERIALIZABLE, setup.policy(2).readMode());
        var session = new LabSession(setup);
        session.advanceTo(new SimTime(50));
        session.command(N6, "x=1");
        session.advanceTo(new SimTime(70));
        session.command(N7, "?x");
        session.advanceTo(new SimTime(80));
        ClusterView view = session.view();
        assertEquals(ReadMode.SERIALIZABLE, view.client(N7).reads());
        assertEquals(N2, view.client(N7).home());
        assertEquals(N1, view.client(N6).home());
        assertEquals(List.of(new ClientView.Operation("?x", ClientView.Status.DONE, "1 @2")), view.client(N7).operations());
        assertEquals(List.of("t=74 QueryAnswered[key=x, value=1, index=2, mode=SERIALIZABLE, invokedAt=70, attempts=1]"),
                session.cluster().network().trace().stream()
                        .filter(event -> event instanceof chronos.network.TraceEvent.Observed(var time, var node, var note)
                                && node.equals(N7) && note instanceof chronos.consensus.QueryAnswered)
                        .map(event -> {
                            var observed = (chronos.network.TraceEvent.Observed) event;
                            return "t=" + observed.time().ticks() + " " + observed.observation();
                        }).toList());
        assertEquals(0L, session.cluster().network().trace().stream()
                .filter(event -> event instanceof chronos.network.TraceEvent.Sent(var time, var message)
                        && message.body() instanceof chronos.consensus.RaftMessage.ReadIndex).count());
        assertEquals(session.view(), LabSession.replay(session.script()).view());
    }
}
