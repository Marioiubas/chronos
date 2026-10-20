package chronos.core;

/** Stable identity of a virtual node, numbered from 1, ordered numerically, shown as {@code nK}. */
public record NodeId(int number) implements Comparable<NodeId> {
    public NodeId {
        if (number < 1) {
            throw new IllegalArgumentException("Node numbers start at 1");
        }
    }

    @Override
    public int compareTo(NodeId other) {
        return Integer.compare(number, other.number);
    }

    @Override
    public String toString() {
        return "n" + number;
    }
}
