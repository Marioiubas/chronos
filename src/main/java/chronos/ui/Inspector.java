package chronos.ui;

import chronos.core.NodeId;
import chronos.visualization.ClientView;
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

/**
 * Details and the log of the selected server, or the operations of the selected client (ADR-0022);
 * a hint when zero or several nodes are selected. A server's details end with its clock and its
 * lease (ADR-0024); the controls the panel adds sit under them.
 */
final class Inspector {
    private static final List<String> FIELDS = List.of("status", "term", "voted for", "leader", "commit", "applied",
            "snapshot", "members", "clock", "lease");
    private static final List<String> CLIENT_FIELDS = List.of("reads", "home", "window", "done", "outstanding",
            "waiting", "abandoned", "session");
    /** Rows for whichever field list is longer; the other leaves its last rows blank. */
    private static final int ROWS = Math.max(FIELDS.size(), CLIENT_FIELDS.size());
    private static final Object[] LOG_COLUMNS = {"#", "term", "command", "committed"};
    private static final Object[] OPERATION_COLUMNS = {"#", "operation", "status", "answer"};

    private final JPanel panel = new JPanel(new BorderLayout(0, 8));
    private final JPanel controls = new JPanel(new GridLayout(0, 1, 0, 4));
    private final JLabel heading = new JLabel();
    private final List<JLabel> names = java.util.stream.IntStream.range(0, ROWS)
            .mapToObj(row -> new JLabel(row < FIELDS.size() ? FIELDS.get(row) : "")).toList();
    private final List<JLabel> values = java.util.stream.IntStream.range(0, ROWS).mapToObj(row -> new JLabel()).toList();
    private List<String> shown = FIELDS;
    private final DefaultTableModel log = new DefaultTableModel(LOG_COLUMNS, 0) {
        @Override
        public boolean isCellEditable(int row, int column) {
            return false;
        }
    };

    Inspector() {
        heading.setFont(heading.getFont().deriveFont(Font.BOLD, 16f));
        var grid = new JPanel(new GridLayout(0, 2, 8, 2));
        for (int i = 0; i < ROWS; i++) {
            grid.add(names.get(i));
            grid.add(values.get(i));
        }
        var top = new JPanel(new BorderLayout(0, 6));
        top.add(heading, BorderLayout.NORTH);
        top.add(grid, BorderLayout.CENTER);
        top.add(controls, BorderLayout.SOUTH);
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

    /** Adds a row of controls under the details, for example the clock's. */
    void addControlRow(JComponent... row) {
        var line = new JPanel(new java.awt.FlowLayout(java.awt.FlowLayout.LEFT, 4, 0));
        for (JComponent control : row) {
            line.add(control);
        }
        controls.add(line);
    }

    void show(ClusterView view, Set<NodeId> selection) {
        log.setRowCount(0);
        if (selection.size() != 1) {
            useFields(FIELDS, LOG_COLUMNS);
            heading.setText(selection.isEmpty() ? "Select a node" : selection.size() + " nodes selected");
            values.forEach(value -> value.setText(""));
            return;
        }
        NodeId selected = selection.iterator().next();
        if (!view.isServer(selected)) {
            showClient(view.client(selected));
            return;
        }
        useFields(FIELDS, LOG_COLUMNS);
        NodeView node = view.node(selected);
        heading.setText("Node " + node.id());
        List<String> texts = List.of(node.status().name().toLowerCase(Locale.ROOT), String.valueOf(node.term()),
                String.valueOf(node.votedFor() == null ? "-" : node.votedFor()),
                String.valueOf(node.leader() == null ? "-" : node.leader()),
                String.valueOf(node.commitIndex()), String.valueOf(node.applied()),
                node.snapshotIndex() == 0 ? "-" : String.valueOf(node.snapshotIndex()), membersText(node),
                node.clock() + " at " + node.rate() + "/1000", leaseText(node));
        for (int i = 0; i < texts.size(); i++) {
            values.get(i).setText(texts.get(i));
        }
        for (EntryView entry : node.log()) {
            log.addRow(new Object[] {entry.index(), entry.term(), entry.command(), entry.committed() ? "yes" : "no"});
        }
    }

    /** A server's own membership (ADR-0026), for example {@code n1,n2,n3}; {@code -} for a spare. */
    static String membersText(NodeView node) {
        return node.members().isEmpty() ? "-"
                : node.members().stream().map(NodeId::toString).collect(java.util.stream.Collectors.joining(","));
    }

    /** A leader's lease in its own clock's ticks (ADR-0024): until when it holds, when it ended, or none. */
    static String leaseText(NodeView node) {
        if (node.leaseEnd() == 0) {
            return "-";
        }
        return node.leaseEnd() > node.clock() ? "until " + node.leaseEnd() : "ended at " + node.leaseEnd();
    }

    private void showClient(ClientView client) {
        useFields(CLIENT_FIELDS, OPERATION_COLUMNS);
        heading.setText("Client " + client.id());
        long done = client.operations().stream().filter(op -> op.status() == ClientView.Status.DONE).count();
        long outstanding = client.operations().stream().filter(op -> op.status() == ClientView.Status.OUTSTANDING).count();
        long waiting = client.operations().stream().filter(op -> op.status() == ClientView.Status.WAITING).count();
        List<String> texts = List.of(client.reads().label(), client.home() == null ? "-" : client.home().toString(),
                String.valueOf(client.window()), String.valueOf(done), String.valueOf(outstanding), String.valueOf(waiting),
                String.valueOf(client.finished() - done), client.sessionText());
        for (int i = 0; i < texts.size(); i++) {
            values.get(i).setText(texts.get(i));
        }
        for (int i = 0; i < client.operations().size(); i++) {
            ClientView.Operation operation = client.operations().get(i);
            log.addRow(new Object[] {i + 1, operation.text(), operation.status().name().toLowerCase(Locale.ROOT),
                    operation.answer() == null ? "" : operation.answer()});
        }
    }

    /** Shows these field names and table columns, the server's or the client's. */
    private void useFields(List<String> fields, Object[] columns) {
        if (shown == fields) {
            return;
        }
        shown = fields;
        for (int i = 0; i < ROWS; i++) {
            names.get(i).setText(i < fields.size() ? fields.get(i) : "");
            values.get(i).setText("");
        }
        log.setColumnIdentifiers(columns);
    }

    String heading() {
        return heading.getText();
    }

    /** The shown value of a field such as {@code "term"}, or for a client {@code "home"}. */
    String value(String field) {
        if (!shown.contains(field)) {
            throw new IllegalArgumentException("No field " + field + " shown now");
        }
        return values.get(shown.indexOf(field)).getText();
    }

    /** The table's column names now. */
    List<String> columns() {
        var columns = new java.util.ArrayList<String>();
        for (int i = 0; i < log.getColumnCount(); i++) {
            columns.add(log.getColumnName(i));
        }
        return columns;
    }

    int rows() {
        return log.getRowCount();
    }

    Object cell(int row, int column) {
        return log.getValueAt(row, column);
    }
}
