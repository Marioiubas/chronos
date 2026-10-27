package chronos.visualization;

import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class LabScriptTest {
    private static final String HEADER =
            "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";

    public static List<TestCase> cases() {
        var suite = new LabScriptTest();
        return List.of(
                new TestCase("LabScriptTest.formatsAndParsesEveryAction", suite::formatsAndParsesEveryAction),
                new TestCase("LabScriptTest.headerCarriesTheWholeSetup", suite::headerCarriesTheWholeSetup),
                new TestCase("LabScriptTest.ignoresBlankAndCommentLines", suite::ignoresBlankAndCommentLines),
                new TestCase("LabScriptTest.rejectsMalformedScriptsWithLineNumbers", suite::rejectsMalformedScriptsWithLineNumbers),
                new TestCase("LabScriptTest.rejectsInconsistentScripts", suite::rejectsInconsistentScripts),
                new TestCase("LabScriptTest.aDriftIsWrittenAfterTheLossOnlyWhenSet", suite::aDriftIsWrittenAfterTheLossOnlyWhenSet)
        );
    }

    private void formatsAndParsesEveryAction() {
        var script = new LabScript(LabSetup.DEFAULT, List.of(
                new LabAction.Command(new SimTime(40), new NodeId(1), "x=1"),
                new LabAction.Partition(new SimTime(50), List.of(new NodeId(2), new NodeId(1), new NodeId(2))),
                new LabAction.Command(new SimTime(55), new NodeId(1), "set key to two words"),
                new LabAction.Crash(new SimTime(110), new NodeId(5)),
                new LabAction.Heal(new SimTime(120)),
                new LabAction.Recover(new SimTime(120), new NodeId(5)),
                new LabAction.Transfer(new SimTime(150), new NodeId(3), new NodeId(4)),
                new LabAction.Clock(new SimTime(160), new NodeId(2), 250)), new SimTime(200));
        String text = script.format();
        assertEquals(HEADER + "\n"
                + "t=40 command n1 x=1\n"
                + "t=50 partition n1,n2\n"
                + "t=55 command n1 set key to two words\n"
                + "t=110 crash n5\n"
                + "t=120 heal\n"
                + "t=120 recover n5\n"
                + "t=150 transfer n3 n4\n"
                + "t=160 clock n2 250\n"
                + "t=200 end\n", text);
        assertEquals(script, LabScript.parse(text));
        // ADR-0024: the lease bound closes the Raft options in the header.
        var leasing = new LabScript(LabSetup.DEFAULT.withPreVote(true).withLeaseBound(1200), List.of(), new SimTime(10));
        assertEquals(HEADER + " prevote=on lease=1200\nt=10 end\n", leasing.format());
        assertEquals(leasing, LabScript.parse(leasing.format()));
    }

    private void headerCarriesTheWholeSetup() {
        var setup = new LabSetup(3, 4, new RaftConfig(30, 45, 10), new NetworkConditions(7, 2, 150));
        var script = new LabScript(setup, List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\n"
                + "t=9 end\n", script.format());
        assertEquals(script, LabScript.parse(script.format()));
        // Field order does not matter when reading.
        assertEquals(setup, LabScript.parse(
                "# chronos-lab/1 loss=150 jitter=2 seed=7 heartbeat=10 timeout=30-45 latency=4 nodes=3\nt=9 end").setup());
        // PreVote (ADR-0012): written only when on, so older scripts keep their exact text; "off" is read too.
        var withPreVote = new LabScript(setup.withPreVote(true), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " prevote=on\nt=9 end\n", withPreVote.format());
        assertEquals(withPreVote, LabScript.parse(withPreVote.format()));
        assertEquals(setup, LabScript.parse(
                "# chronos-lab/1 prevote=off nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\n"
                        + "t=9 end").setup());
        assertRejected("Line 1: Expected prevote=on or prevote=off but got yes", HEADER + " prevote=yes\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field prevote=on",
                HEADER + " prevote=off prevote=on\nt=1 end");
        assertRejected("Line 1: The header needs", "# chronos-lab/1 prevote=on\nt=1 end");
        // CheckQuorum (ADR-0013) works the same way, alone or after prevote=on.
        var withCheckQuorum = new LabScript(setup.withCheckQuorum(true), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " checkquorum=on\nt=9 end\n", withCheckQuorum.format());
        assertEquals(withCheckQuorum, LabScript.parse(withCheckQuorum.format()));
        var withBoth = new LabScript(setup.withPreVote(true).withCheckQuorum(true), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " prevote=on checkquorum=on\nt=9 end\n", withBoth.format());
        assertEquals(withBoth, LabScript.parse(withBoth.format()));
        assertEquals(setup, LabScript.parse(
                "# chronos-lab/1 checkquorum=off nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\n"
                        + "t=9 end").setup());
        assertRejected("Line 1: Expected checkquorum=on or checkquorum=off but got 1", HEADER + " checkquorum=1\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field checkquorum=on",
                HEADER + " checkquorum=on checkquorum=on\nt=1 end");
        // A snapshot threshold (ADR-0020) is written only when above 0, after the options; 0 is read too.
        var compacting = new LabScript(setup.withPreVote(true).withSnapshotThreshold(16), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " prevote=on snapshot=16\nt=9 end\n", compacting.format());
        assertEquals(compacting, LabScript.parse(compacting.format()));
        assertEquals(16, compacting.setup().config().snapshotThreshold());
        assertEquals(setup, LabScript.parse(
                "# chronos-lab/1 snapshot=0 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\n"
                        + "t=9 end").setup());
        assertEquals(script.format(), new LabScript(setup.withSnapshotThreshold(0), List.of(), new SimTime(9)).format());
        assertRejected("Line 1: The snapshot threshold is 0 (never) or a number of entries", HEADER + " snapshot=-1\nt=1 end");
        assertRejected("Line 1: For input string", HEADER + " snapshot=many\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field snapshot=2",
                HEADER + " snapshot=1 snapshot=2\nt=1 end");
        // The vote lease (ADR-0021) is written only when on, after CheckQuorum and before the threshold.
        var leased = new LabScript(setup.withCheckQuorum(true).withVoteLease(true).withSnapshotThreshold(4), List.of(),
                new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " checkquorum=on leasevote=on snapshot=4\nt=9 end\n", leased.format());
        assertEquals(leased, LabScript.parse(leased.format()));
        assertTrue(LabScript.parse(leased.format()).setup().config().voteLease());
        assertEquals(setup, LabScript.parse(
                "# chronos-lab/1 leasevote=off nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\n"
                        + "t=9 end").setup());
        assertRejected("Line 1: Expected leasevote=on or leasevote=off but got yes", HEADER + " leasevote=yes\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field leasevote=on",
                HEADER + " leasevote=on leasevote=on\nt=1 end");
        // Read batching (ADR-0027) is written only when on, after the lease bound and before the clients; a header
        // without it reads as off and formats to the same text.
        var batching = new LabScript(setup.withVoteLease(true).withLeaseBound(1100).withBatchReads(true)
                .withClients(2, chronos.consensus.ReadMode.READ_INDEX, 1), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " leasevote=on lease=1100 batchreads=on clients=2\nt=9 end\n", batching.format());
        assertEquals(batching, LabScript.parse(batching.format()));
        assertTrue(LabScript.parse(batching.format()).setup().config().batchReads());
        var alone = new LabScript(setup.withBatchReads(true), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " batchreads=on\nt=9 end\n", alone.format());
        assertEquals(alone, LabScript.parse(alone.format()));
        assertFalse(LabScript.parse(script.format()).setup().config().batchReads());
        assertEquals(script.format(), LabScript.parse(script.format()).format());
        assertEquals(setup, LabScript.parse(
                "# chronos-lab/1 batchreads=off nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\n"
                        + "t=9 end").setup());
        assertRejected("Line 1: Expected batchreads=on or batchreads=off but got maybe", HEADER + " batchreads=maybe\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field batchreads=on",
                HEADER + " batchreads=on batchreads=on\nt=1 end");
        // FIFO order (ADR-0028) is written only when on, right after the window and before the spares.
        var clients = setup.withClients(2, ReadMode.READ_INDEX, 4).withSpares(1);
        var ordered = new LabScript(clients.withFifo(true), List.of(), new SimTime(9));
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " clients=2 window=4 fifo=on spares=1\nt=9 end\n", ordered.format());
        assertEquals(ordered, LabScript.parse(ordered.format()));
        assertTrue(LabScript.parse(ordered.format()).setup().fifo());
        assertEquals("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150"
                + " clients=2 window=4 spares=1\nt=9 end\n", new LabScript(clients, List.of(), new SimTime(9)).format());
        assertEquals(clients, LabScript.parse("# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7"
                + " jitter=2 loss=150 clients=2 window=4 fifo=off spares=1\nt=9 end").setup());
        assertRejected("Line 1: FIFO order needs clients (ADR-0028)", HEADER + " fifo=on\nt=1 end");
        assertRejected("Line 1: Expected fifo=on or fifo=off but got yes", HEADER + " clients=1 fifo=yes\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field fifo=on", HEADER + " clients=1 fifo=on fifo=on\nt=1 end");
    }

    private void aDriftIsWrittenAfterTheLossOnlyWhenSet() {
        // ADR-0029: drift=D follows loss= and comes before every other optional field; without a drift the header keeps
        // its exact text, and drift=0, when read, means no drift.
        var drifting = LabSetup.DEFAULT.with(new NetworkConditions(0, 0, 0, 300));
        var script = new LabScript(drifting, List.of(), new SimTime(9));
        assertEquals(HEADER + " drift=300\nt=9 end\n", script.format());
        assertEquals(script, LabScript.parse(script.format()));
        assertEquals(300, LabScript.parse(script.format()).setup().conditions().maxDriftPerMille());
        var leasing = new LabScript(drifting.withVoteLease(true).withLeaseBound(1100), List.of(), new SimTime(9));
        assertEquals(HEADER + " drift=300 leasevote=on lease=1100\nt=9 end\n", leasing.format());
        assertEquals(leasing, LabScript.parse(leasing.format()));
        assertEquals(HEADER + "\nt=9 end\n", new LabScript(LabSetup.DEFAULT, List.of(), new SimTime(9)).format());
        assertEquals(LabSetup.DEFAULT, LabScript.parse(HEADER + " drift=0\nt=9 end").setup());
        assertRejected("Line 1: Clock drift must be within 0..999 per mille, not 1000", HEADER + " drift=1000\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field drift=2", HEADER + " drift=1 drift=2\nt=1 end");
    }

    private void ignoresBlankAndCommentLines() {
        var parsed = LabScript.parse("\n" + HEADER + "\r\n\r\n# a comment\r\nt=3 heal\r\n\r\nt=4 end\r\n");
        assertEquals(List.of(new LabAction.Heal(new SimTime(3))), parsed.actions());
        assertEquals(new SimTime(4), parsed.end());
    }

    private void rejectsMalformedScriptsWithLineNumbers() {
        assertRejected("Missing the chronos-lab/1 header", "");
        assertRejected("Line 1: Expected a header", "# chronos-lab/2 nodes=5\nt=1 end");
        assertRejected("Line 1: The header needs", "# chronos-lab/1 nodes=5\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field nodes=5", HEADER + " nodes=5\nt=1 end");
        assertRejected("Line 1: Unexpected or repeated header field speed=3",
                HEADER.replace("loss=0", "speed=3") + "\nt=1 end");
        assertRejected("Line 1: Expected timeout=MIN-MAX", HEADER.replace("20-40", "20") + "\nt=1 end");
        assertRejected("Missing the end line", HEADER + "\nt=1 heal");
        assertRejected("Line 2: Expected t=TICK", HEADER + "\n5 heal\nt=6 end");
        assertRejected("Line 2: Unknown action explode", HEADER + "\nt=5 explode n1\nt=6 end");
        assertRejected("Line 2: Expected a node like n3 but got 'x3'", HEADER + "\nt=5 crash x3\nt=6 end");
        assertRejected("Line 2: Expected clock NODE RATE", HEADER + "\nt=5 clock n1\nt=6 end");
        assertRejected("Line 2: A clock rate is 1 to 4000 per thousand, not 0", HEADER + "\nt=5 clock n1 0\nt=6 end");
        assertRejected("Line 1: A lease needs the vote lease or PreVote", HEADER + " lease=1100\nt=6 end");
        assertRejected("Line 2: Expected a node like n3 but got 'n0'", HEADER + "\nt=5 crash n0\nt=6 end");
        assertRejected("Line 2: Expected a node like n3 but got ''", HEADER + "\nt=5 partition n1,\nt=6 end");
        assertRejected("Line 2: heal takes no argument", HEADER + "\nt=5 heal n1\nt=6 end");
        assertRejected("Line 2: Expected command NODE TEXT", HEADER + "\nt=5 command n1\nt=6 end");
        assertRejected("Line 2: A command is non-empty text", HEADER + "\nt=5 command n1 x=1 \nt=6 end");
        assertRejected("Line 2: Expected transfer NODE TARGET", HEADER + "\nt=5 transfer n1\nt=6 end");
        assertRejected("Line 2: Expected transfer NODE TARGET", HEADER + "\nt=5 transfer n1 n2 n3\nt=6 end");
        assertRejected("Line 2: Expected a node like n3 but got 'x2'", HEADER + "\nt=5 transfer n1 x2\nt=6 end");
        assertRejected("Line 3: Nothing may follow the end line", HEADER + "\nt=5 end\nt=6 heal");
        assertRejected("Line 2: ", HEADER + "\nt=-1 heal\nt=6 end");
    }

    private void rejectsInconsistentScripts() {
        assertRejected("Actions must be in tick order: t=4 heal", HEADER + "\nt=5 heal\nt=4 heal\nt=6 end");
        assertRejected("The end tick 4 precedes the last action", HEADER + "\nt=5 heal\nt=4 end");
        assertRejected("Unknown node n6 in: t=5 crash n6", HEADER + "\nt=5 crash n6\nt=6 end");
        // The fewest nodes a script's actions can run on (ADR-0015): the highest named, at least one.
        assertEquals(1, LabScript.parse(HEADER + "\nt=5 heal\nt=6 end").minimumNodes());
        assertEquals(4, LabScript.parse(HEADER + "\nt=5 partition n1,n4\nt=6 crash n2\nt=7 end").minimumNodes());
        assertEquals(5, LabScript.parse(HEADER + "\nt=5 command n5 x=1\nt=6 recover n3\nt=7 end").minimumNodes());
        assertEquals(3, LabScript.parse(HEADER + "\nt=5 recover n3\nt=7 end").minimumNodes());
        // A transfer names two nodes; either may be the highest.
        assertEquals(4, LabScript.parse(HEADER + "\nt=5 transfer n1 n4\nt=7 end").minimumNodes());
        assertEquals(4, LabScript.parse(HEADER + "\nt=5 transfer n4 n2\nt=7 end").minimumNodes());
        assertRejected("Unknown node n6 in: t=5 transfer n1 n6", HEADER + "\nt=5 transfer n1 n6\nt=6 end");
        // ADR-0033: an automatic transfer names one node, which the word auto follows, and reads back as itself.
        var automatic = LabScript.parse(HEADER + "\nt=5 transfer n3 auto\nt=7 end");
        assertEquals(List.of(new LabAction.AutoTransfer(new SimTime(5), new NodeId(3))), automatic.actions());
        assertEquals(3, automatic.minimumNodes());
        assertEquals(HEADER + "\nt=5 transfer n3 auto\nt=7 end\n", automatic.format());
        assertRejected("Line 2: Expected transfer NODE TARGET", HEADER + "\nt=5 transfer n1 auto n2\nt=6 end");
        assertRejected("Line 2: Expected a node like n3 but got 'auto'", HEADER + "\nt=5 transfer auto n1\nt=6 end");
        assertThrows(NullPointerException.class, () -> new LabAction.AutoTransfer(SimTime.ZERO, null));
        assertThrows(IllegalArgumentException.class,
                () -> new LabAction.Partition(SimTime.ZERO, List.of()));
        assertThrows(IllegalArgumentException.class,
                () -> new LabAction.Command(SimTime.ZERO, new NodeId(1), " x"));
        assertThrows(IllegalArgumentException.class,
                () -> new LabAction.Command(SimTime.ZERO, new NodeId(1), "a\nb"));
        assertThrows(NullPointerException.class, () -> new LabAction.Transfer(SimTime.ZERO, new NodeId(1), null));
        assertThrows(NullPointerException.class, () -> new LabAction.Transfer(SimTime.ZERO, null, new NodeId(1)));
        assertThrows(IllegalArgumentException.class, () -> new LabSetup(0, 2, LabSetup.DEFAULT.config(),
                NetworkConditions.FIXED));
        assertThrows(IllegalArgumentException.class, () -> new LabSetup(5, 0, LabSetup.DEFAULT.config(),
                NetworkConditions.FIXED));
    }

    private static void assertRejected(String expectedFragment, String text) {
        try {
            LabScript.parse(text);
        } catch (IllegalArgumentException rejected) {
            assertTrue(rejected.getMessage().contains(expectedFragment));
            return;
        }
        throw new AssertionError("Expected rejection containing: " + expectedFragment);
    }
}
