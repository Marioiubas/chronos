package chronos.experiment;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;

/**
 * A rectangular table of text cells with named columns (ADR-0011): one row per run, or
 * one row per group in a {@link #summary}. Empty cells mean "no value".
 */
public record ResultTable(List<String> columns, List<List<String>> rows) {
    public ResultTable {
        columns = List.copyOf(columns);
        if (columns.isEmpty() || columns.stream().distinct().count() != columns.size()) {
            throw new IllegalArgumentException("Columns must be non-empty and distinct");
        }
        var copies = new ArrayList<List<String>>();
        for (List<String> row : rows) {
            if (row.size() != columns.size()) {
                throw new IllegalArgumentException("Every row needs " + columns.size() + " cells: " + row);
            }
            copies.add(List.copyOf(row));
        }
        rows = List.copyOf(copies);
    }

    /** The values of one column, top to bottom. */
    public List<String> column(String name) {
        int index = indexOf(name);
        return rows.stream().map(row -> row.get(index)).toList();
    }

    /** The rows whose cell in each named column equals the given value, in order, under the same columns. */
    public ResultTable rowsWhere(Map<String, String> cells) {
        var wanted = new ArrayList<Map.Entry<Integer, String>>();
        cells.forEach((column, value) -> wanted.add(Map.entry(indexOf(column), Objects.requireNonNull(value, "value"))));
        var selected = rows.stream()
                .filter(row -> wanted.stream().allMatch(cell -> row.get(cell.getKey()).equals(cell.getValue())))
                .toList();
        return new ResultTable(columns, selected);
    }

    /** RFC 4180 CSV: a header line, then one line per row, each ending in a newline. */
    public String toCsv() {
        var text = new StringBuilder();
        text.append(csvLine(columns));
        rows.forEach(row -> text.append(csvLine(row)));
        return text.toString();
    }

    /**
     * One row per distinct combination of {@code keys}, in order of first appearance,
     * with the group's row count and, for each metric column, the number of non-empty
     * values and their mean (two decimals), minimum, and maximum.
     */
    public ResultTable summary(List<String> keys, List<String> metrics) {
        var summaryColumns = new ArrayList<>(keys);
        summaryColumns.add("runs");
        for (String metric : metrics) {
            summaryColumns.addAll(List.of(metric + "_n", metric + "_mean", metric + "_min", metric + "_max"));
        }
        List<Integer> keyIndexes = keys.stream().map(this::indexOf).toList();
        List<Integer> metricIndexes = metrics.stream().map(this::indexOf).toList();
        var groups = new ArrayList<List<String>>();
        var members = new ArrayList<List<List<String>>>();
        for (List<String> row : rows) {
            List<String> key = keyIndexes.stream().map(row::get).toList();
            int group = groups.indexOf(key);
            if (group < 0) {
                groups.add(key);
                members.add(new ArrayList<>());
                group = groups.size() - 1;
            }
            members.get(group).add(row);
        }
        var summaryRows = new ArrayList<List<String>>();
        for (int g = 0; g < groups.size(); g++) {
            var out = new ArrayList<>(groups.get(g));
            out.add(Integer.toString(members.get(g).size()));
            for (int metricIndex : metricIndexes) {
                out.addAll(describe(members.get(g).stream().map(row -> row.get(metricIndex)).toList()));
            }
            summaryRows.add(out);
        }
        return new ResultTable(summaryColumns, summaryRows);
    }

    /**
     * The number of non-empty cells and their mean (two decimals), minimum, and maximum;
     * {@code 0} and three empty cells when every cell is empty.
     */
    static List<String> describe(List<String> cells) {
        long count = 0;
        long sum = 0;
        long min = Long.MAX_VALUE;
        long max = Long.MIN_VALUE;
        for (String cell : cells) {
            if (cell.isEmpty()) {
                continue;
            }
            long value = Long.parseLong(cell);
            count++;
            sum = Math.addExact(sum, value);
            min = Math.min(min, value);
            max = Math.max(max, value);
        }
        if (count == 0) {
            return List.of("0", "", "", "");
        }
        String mean = String.format(Locale.ROOT, "%.2f", (double) sum / count);
        return List.of(Long.toString(count), mean, Long.toString(min), Long.toString(max));
    }

    private int indexOf(String column) {
        int index = columns.indexOf(Objects.requireNonNull(column, "column"));
        if (index < 0) {
            throw new IllegalArgumentException("Unknown column " + column);
        }
        return index;
    }

    private static String csvLine(List<String> cells) {
        var line = new StringBuilder();
        for (int i = 0; i < cells.size(); i++) {
            if (i > 0) {
                line.append(',');
            }
            String cell = cells.get(i);
            if (cell.contains(",") || cell.contains("\"") || cell.contains("\n") || cell.contains("\r")) {
                line.append('"').append(cell.replace("\"", "\"\"")).append('"');
            } else {
                line.append(cell);
            }
        }
        return line.append('\n').toString();
    }
}
