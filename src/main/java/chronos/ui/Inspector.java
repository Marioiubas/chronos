package chronos.ui;

import chronos.core.NodeId;
import chronos.visualization.ClusterView;
import chronos.visualization.EntryView;
import chronos.visualization.NodeView;
import java.awt.BorderLayout;
import java.awt.Dimension;
import java.awt.Font;
import java.awt.GridLayout;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import javax.swing.BorderFactory;
import javax.swing.JComponent;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JTable;
import javax.swing.table.DefaultTableModel;

/** Details and the log of the selected node; a hint when zero or several nodes are selected. */
final class Inspector {
    private static final List<String> FIELDS = List.of("status", "term", "voted for", "leader", "commit", "applied",
            "snapshot");

    private final JPanel panel = new JPanel(new BorderLayout(0, 8));
    private final JLabel heading = new JLabel();
    private final List<JLabel> values = FIELDS.stream().map(field -> new JLabel()).toList();
    private final DefaultTableModel log = new DefaultTableModel(new Object[] {"#", "term", "command", "committed"}, 0) {
        @Override
        public boolean isCellEditable(int row, int column) {
            return false;
        }
    };

    Inspector() {
        heading.setFont(heading.getFont().deriveFont(Font.BOLD, 16f));
        var grid = new JPanel(new GridLayout(0, 2, 8, 2));
        for (int i = 0; i < FIELDS.size(); i++) {
            grid.add(new JLabel(FIELDS.get(i)));
            grid.add(values.get(i));
        }
        var top = new JPanel(new BorderLayout(0, 6));
        top.add(heading, BorderLayout.NORTH);
        top.add(grid, BorderLayout.CENTER);
        panel.add(top, BorderLayout.NORTH);
        var table = new JTable(log);
        table.setFillsViewportHeight(true);
        panel.add(new JScrollPane(table), BorderLayout.CENTER);
        panel.setBorder(BorderFactory.createEmptyBorder(10, 10, 10, 10));
        panel.setPreferredSize(new Dimension(320, 520));
    }

    JComponent component() {
        return panel;
    }

    void show(ClusterView view, Set<NodeId> selection) {
        log.setRowCount(0);
        if (selection.size() != 1) {
            heading.setText(selection.isEmpty() ? "Select a node" : selection.size() + " nodes selected");
            values.forEach(value -> value.setText(""));
            return;
        }
        NodeView node = view.node(selection.iterator().next());
        heading.setText("Node " + node.id());
        List<String> texts = List.of(node.status().name().toLowerCase(Locale.ROOT), String.valueOf(node.term()),
                String.valueOf(node.votedFor() == null ? "-" : node.votedFor()),
                String.valueOf(node.leader() == null ? "-" : node.leader()),
                String.valueOf(node.commitIndex()), String.valueOf(node.applied()),
                node.snapshotIndex() == 0 ? "-" : String.valueOf(node.snapshotIndex()));
        for (int i = 0; i < texts.size(); i++) {
            values.get(i).setText(texts.get(i));
        }
        for (EntryView entry : node.log()) {
            log.addRow(new Object[] {entry.index(), entry.term(), entry.command(), entry.committed() ? "yes" : "no"});
        }
    }

    String heading() {
        return heading.getText();
    }

    /** The shown value of a field such as {@code "term"}. */
    String value(String field) {
        return values.get(FIELDS.indexOf(field)).getText();
    }

    int rows() {
        return log.getRowCount();
    }

    Object cell(int row, int column) {
        return log.getValueAt(row, column);
    }
}
