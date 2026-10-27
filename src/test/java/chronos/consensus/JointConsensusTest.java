package chronos.consensus;

import chronos.core.NodeId;
import chronos.testing.TestSupport.TestCase;
import java.util.List;
import java.util.TreeSet;
import static chronos.testing.TestSupport.*;

/** ADR-0032: one real RaftNode (n1) making or following joint changes and catching servers up ahead, against scripted peers. */
public final class JointConsensusTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    private static final List<NodeId> FIVE = List.of(N1, N2, N3, N4, N5);
    private static final Membership OLD = Membership.of(List.of(N1, N2, N3));
    private static final Membership NEW = Membership.of(List.of(N1, N4, N5));
    private static final Membership JOINT = OLD.jointWith(NEW);

    public static List<TestCase> cases() {
        var suite = new JointConsensusTest();
        return List.of(
                new TestCase("JointConsensusTest.jointMajoritiesNeedBothHalves", suite::jointMajoritiesNeedBothHalves)
        );
    }

    private void jointMajoritiesNeedBothHalves() {
        assertEquals("n1,n2,n3->n1,n4,n5", JOINT.toString());
        assertEquals(Membership.of(FIVE).members(), JOINT.members());
        assertTrue(JOINT.isJoint() && JOINT.contains(N2) && JOINT.contains(N5));
        assertFalse(JOINT.isMajority(List.of(N1, N2, N3)));
        assertFalse(JOINT.isMajority(List.of(N1, N4, N5)));
        assertTrue(JOINT.isMajority(List.of(N2, N3, N4, N5)));
        assertTrue(JOINT.isMajority(List.of(N1, N2, N4)));
        assertEquals(NEW, JOINT.leaving());
        assertTrue(OLD.mayChangeTo(JOINT) && JOINT.mayChangeTo(NEW));
        assertFalse(OLD.mayChangeTo(NEW) || JOINT.mayChangeTo(OLD) || JOINT.mayChangeTo(JOINT));
        assertThrows(IllegalStateException.class, () -> JOINT.with(N4));
        assertThrows(IllegalStateException.class, OLD::leaving);
        assertThrows(IllegalArgumentException.class, () -> new JointChange(JOINT));
        assertThrows(IllegalArgumentException.class, () -> new JointChange(Membership.EMPTY));
        assertThrows(IllegalArgumentException.class, () -> new Membership(OLD.incoming(), OLD.incoming()));
        assertThrows(IllegalArgumentException.class, () -> new Membership(new TreeSet<>(), OLD.incoming()));
        assertTrue(new JointChange(NEW).changes(OLD));
        assertFalse(new JointChange(OLD).changes(OLD));
    }
}
