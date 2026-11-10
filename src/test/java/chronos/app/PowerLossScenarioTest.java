package chronos.app;

import chronos.consensus.DiskRestored;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import chronos.visualization.LabScript;
import chronos.visualization.LabSetup;
import java.util.ArrayList;
import java.util.List;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0038: the power-loss demo's runs, with the ticks derived by hand from its traces (five servers, latency 2, the
 * demos' timing, disk 4), and its command line.
 */
public final class PowerLossScenarioTest {
    private static final RaftConfig DISK = RaftScenario.CONFIG.withDiskDelay(PowerLossScenario.DISK);

    public static List<TestCase> cases() {
        var suite = new PowerLossScenarioTest();
        return List.of(
                new TestCase("PowerLossScenarioTest.answeringEarlyLosesACommittedWrite", suite::answeringEarlyLosesACommittedWrite),
                new TestCase("PowerLossScenarioTest.persistingFirstLosesNothingItAcknowledged", suite::persistingFirstLosesNothingItAcknowledged),
                new TestCase("PowerLossScenarioTest.answeringEarlyElectsASecondLeaderOfATerm", suite::answeringEarlyElectsASecondLeaderOfATerm),
                new TestCase("PowerLossScenarioTest.tornWritesKeepThePrefixTheirDrawsGive", suite::tornWritesKeepThePrefixTheirDrawsGive),
                new TestCase("PowerLossScenarioTest.theCommandLineTakesTheDiskOptions", suite::theCommandLineTakesTheDiskOptions),
                new TestCase("PowerLossScenarioTest.theLabCommandGivesItsServersTheDisk", suite::theLabCommandGivesItsServersTheDisk)
        );
    }

    private static PowerLossScenario.Run run(PowerLossScenario.Variant variant, RaftConfig config, long seed) {
        return PowerLossScenario.run(variant, RaftScenario.NODES, Mesh.uniform(RaftScenario.LATENCY), config,
                new NetworkConditions(seed, 0, 0));
    }

    /** Each server's {@code DiskRestored} notes, as {@code t=83 n2 kept=0 lost=1 term=1 last=3}. */
    private static List<String> restores(PowerLossScenario.Run run) {
        var notes = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Observed(var time, NodeId node, DiskRestored restored)) {
                notes.add("t=" + time.ticks() + " " + node + " kept=" + restored.kept() + " lost=" + restored.lost()
                        + " term=" + restored.term() + " last=" + restored.lastIndex());
            }
        }
        return notes;
    }

    private void answeringEarlyLosesACommittedWrite() {
        // Seed 0, persist=later. n1 leads term 1. The client's third write reaches n1 at t=58: n1 appends it at index 4
        // (its sync due at 62) and sends it at once; the followers append it at t=60 (their syncs due at 64) and answer
        // at once; at t=62 n1 commits and applies it, and its sync makes it durable on n1. The power fails at t=63:
        // every follower loses its one unsynced write. At t=83 they return with logs ending at index 3, three of
        // them elect n3 for term 2 against n1's longer log, and n3's no-op takes index 4: applied there by n3 at t=115
        // and by the others at t=120, where x=3 had been applied (five violations), and at the end x=3 is in no log
        // and not in the leader's (two more).
        var run = run(PowerLossScenario.Variant.WRITES, DISK.withPersistLater(true), 0);
        assertEquals(63L, run.off().ticks());
        assertEquals(83L, run.on().ticks());
        assertEquals(List.of("t=83 n2 kept=0 lost=1 term=1 last=3", "t=83 n3 kept=0 lost=1 term=1 last=3",
                "t=83 n4 kept=0 lost=1 term=1 last=3", "t=83 n5 kept=0 lost=1 term=1 last=3"), restores(run));
        var violations = run.cluster().violations();
        assertEquals(7, violations.size());
        assertEquals("t=115 n3: applied LogEntry[term=2, command=noop] at index 4 where LogEntry[term=1, command=x=3,"
                + " request=n6#3] was applied before", violations.getFirst());
        assertEquals("applied entry 4 LogEntry[term=1, command=x=3, request=n6#3] is stored on only 0 of 5 logs",
                violations.get(5));
        // The client heard that x=3 succeeded (at t=64): acknowledged, then lost.
        assertEquals("completed", ClientScenario.outcome(run.cluster(), "x=3"));
    }

    private void persistingFirstLosesNothingItAcknowledged() {
        // Seed 0, persisting first. The third write reaches n1 at t=74; n1 sends it only after its sync at 78; the
        // followers get it at 80 and answer after their syncs at 84; n1 commits and applies it at t=86, 12 ticks after
        // appending it where answering early took 4: 2 × 4 more. The power fails at t=87, when the entry is durable on
        // every server; nothing acknowledged is lost, and no server lost a write.
        var run = run(PowerLossScenario.Variant.WRITES, DISK, 0);
        assertEquals(87L, run.off().ticks());
        assertEquals(List.of(), run.cluster().violations());
        assertTrue(restores(run).stream().allMatch(note -> note.contains(" lost=0 ")));
        assertEquals("none", PowerLossScenario.lost(run.cluster()));
        assertEquals(6L, PowerLossScenario.acknowledged(run.cluster()));
    }

    private void answeringEarlyElectsASecondLeaderOfATerm() {
        // Seed 1, persist=later. n4 is first observed leading term 1 at t=26; the power fails at t=27, before its voters'
        // syncs: n1, n2, n3, and n5 lose their term 1 and vote (two writes each), n4 keeps term 1 and its own vote and
        // loses its no-op. Back at t=47, n1 stands for term 1 again and n2, n3, and n5, back at term 0, grant it: a
        // second leader of term 1 at t=71.
        var run = run(PowerLossScenario.Variant.ELECTION, DISK.withPersistLater(true), 1);
        assertEquals(27L, run.off().ticks());
        assertEquals(List.of("t=47 n1 kept=0 lost=2 term=0 last=0", "t=47 n2 kept=0 lost=2 term=0 last=0",
                "t=47 n3 kept=0 lost=2 term=0 last=0", "t=47 n4 kept=0 lost=1 term=1 last=0",
                "t=47 n5 kept=0 lost=2 term=0 last=0"), restores(run));
        assertEquals(List.of("t=71 n1: second leader in term 1 (first: n4)"), run.cluster().violations());
        // Persisting first, the same seed elects n4 later (its votes wait for the syncs) and loses nothing it told.
        var first = run(PowerLossScenario.Variant.ELECTION, DISK, 1);
        assertEquals(List.of(), first.cluster().violations());
    }

    private void tornWritesKeepThePrefixTheirDrawsGive() {
        // Seed 0, persist=later, torn writes: each follower keeps 0 or 1 of its one unsynced write, by the first draw of
        // its disk stream with bound 2 (n2: 1, n3: 1, n4: 0, n5: 0). x=3 survives on n1, n2, and n3, a majority, so no
        // committed entry is lost.
        for (long node = 2; node <= 5; node++) {
            assertEquals(node <= 3 ? 1L : 0L, chronos.simulation.SplitMix64.stream(0, 4, node).nextLong(2));
        }
        var run = run(PowerLossScenario.Variant.WRITES, DISK.withPersistLater(true).withTornWrites(true), 0);
        assertEquals(List.of("t=83 n2 kept=1 lost=0 term=1 last=4", "t=83 n3 kept=1 lost=0 term=1 last=4",
                "t=83 n4 kept=0 lost=1 term=1 last=3", "t=83 n5 kept=0 lost=1 term=1 last=3"), restores(run));
        assertEquals(List.of(), run.cluster().violations());
        // The summary's lost= names only the servers that lost writes (build audit, mutant BA7).
        assertEquals("n4:1,n5:1", PowerLossScenario.lost(run.cluster()));
    }

    private void theCommandLineTakesTheDiskOptions() {
        var raft = ChronosApplication.raftOptions(List.of("disk=3", "persist=later", "torn=on"));
        assertEquals(3, raft.config().diskDelay());
        assertTrue(raft.config().persistLater() && raft.config().tornWrites());
        assertEquals("raft-election-disk3-later-torn", RaftReport.name(RaftScenario.NAME, raft.config()));
        // The order does not matter; answering early or tearing without a disk does.
        assertEquals(raft.config(), ChronosApplication.raftOptions(List.of("torn=on", "persist=later", "disk=3")).config());
        // Named without a disk, persist= and torn= are refused, even with the defaults' values (plan audit m1).
        for (List<String> bad : List.of(List.of("persist=later"), List.of("torn=on"), List.of("persist=first"),
                List.of("torn=off"), List.of("disk=0", "persist=first"), List.of("disk=2", "persist=soon"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.raftOptions(bad));
        }
        // The withers later option paths apply keep a named disk (plan audit M3): a lease bound, the drift demo's lease,
        // and the sessions demo's bound and timeout.
        var named = List.of("disk=3", "persist=later", "torn=on");
        var leased = new ArrayList<>(named);
        leased.addAll(List.of("prevote=on", "lease=1100"));
        var bounded = new ArrayList<>(named);
        bounded.add("maxsessions=2");
        for (RaftConfig config : List.of(ChronosApplication.raftOptions(leased).config(),
                ChronosApplication.driftOptions(named).config(), ChronosApplication.sessionsOptions(bounded).config())) {
            assertEquals(List.of(3, true, true), List.of(config.diskDelay(), config.persistLater(), config.tornWrites()));
        }
        assertEquals(1100, ChronosApplication.raftOptions(leased).config().leaseBound());
        assertEquals(2, ChronosApplication.sessionsOptions(bounded).config().maxSessions());
        // The power-loss demo has a disk of 4 of its own, and refuses none.
        assertEquals(4, ChronosApplication.powerOptions(List.of("persist=later")).config().diskDelay());
        assertEquals(2, ChronosApplication.powerOptions(List.of("disk=2")).config().diskDelay());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.powerOptions(List.of("disk=0")));
        // The demo keeps a disk it is given (from the command line or a cluster line) and adds its own to none.
        assertEquals(2, PowerLossScenario.withDisk(RaftScenario.CONFIG.withDiskDelay(2)).diskDelay());
        assertEquals(4, PowerLossScenario.withDisk(RaftScenario.CONFIG).diskDelay());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("power-loss", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("power-loss", List.of("crash")));
        // Without the options every name is as before.
        assertEquals("raft-election", RaftReport.name(RaftScenario.NAME, RaftScenario.CONFIG));
    }

    private void theLabCommandGivesItsServersTheDisk() {
        // The lab's options carry the disk, its rule, and its tears into the laboratory's setup, and its scripts' header
        // after the anchor (plan audit M3); without them the lab has no disk and its header is as before.
        LabSetup lab = ChronosApplication.labOptions(List.of("disk=4", "persist=later", "torn=on", "clients=1"));
        assertEquals(List.of(4, true, true), List.of(lab.config().diskDelay(), lab.config().persistLater(),
                lab.config().tornWrites()));
        assertEquals("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=4"
                + " persist=later torn=on clients=1\nt=60 end\n", new LabScript(lab, List.of(), new SimTime(60)).format());
        LabSetup first = ChronosApplication.labOptions(List.of("disk=2"));
        assertEquals(List.of(2, false, false), List.of(first.config().diskDelay(), first.config().persistLater(),
                first.config().tornWrites()));
        LabSetup plain = ChronosApplication.labOptions(List.of());
        assertEquals(0, plain.config().diskDelay());
        assertEquals(LabSetup.DEFAULT, plain);
        assertEquals("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0\nt=60 end\n",
                new LabScript(plain, List.of(), new SimTime(60)).format());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.labOptions(List.of("torn=on")));
    }
}
