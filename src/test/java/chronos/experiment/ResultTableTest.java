package chronos.experiment;

import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class ResultTableTest {
    public static List<TestCase> cases() {
        var suite = new ResultTableTest();
        return List.of(
                new TestCase("ResultTableTest.writesCsvWithQuotingOnlyWhereNeeded", suite::writesCsvWithQuotingOnlyWhereNeeded),
                new TestCase("ResultTableTest.summarizesGroupsInOrderOfFirstAppearance", suite::summarizesGroupsInOrderOfFirstAppearance),
                new TestCase("ResultTableTest.rejectsRaggedTablesAndUnknownColumns", suite::rejectsRaggedTablesAndUnknownColumns),
                new TestCase("ResultTableTest.selectsRowsByCellsInOrder", suite::selectsRowsByCellsInOrder)
        );
    }

    private void writesCsvWithQuotingOnlyWhereNeeded() {
        var table = new ResultTable(List.of("name", "note"), List.of(
                List.of("plain", "a,b"),
                List.of("say \"hi\"", ""),
                List.of("line", "one\ntwo"),
                List.of("return", "one\rtwo")));
        assertEquals("name,note\nplain,\"a,b\"\n\"say \"\"hi\"\"\",\nline,\"one\ntwo\"\nreturn,\"one\rtwo\"\n",
                table.toCsv());
        assertEquals(List.of("a,b", "", "one\ntwo", "one\rtwo"), table.column("note"));
    }

    private void summarizesGroupsInOrderOfFirstAppearance() {
        var runs = new ResultTable(List.of("scenario", "seed", "ticks", "terms"), List.of(
                List.of("b", "1", "10", "1"),
                List.of("a", "1", "", "2"),
                List.of("b", "2", "13", "3"),
                List.of("a", "2", "", "4"),
                List.of("b", "3", "20", "2")));
        var summary = runs.summary(List.of("scenario"), List.of("ticks", "terms"));
        assertEquals(List.of("scenario", "runs", "ticks_n", "ticks_mean", "ticks_min", "ticks_max",
                "terms_n", "terms_mean", "terms_min", "terms_max"), summary.columns());
        assertEquals(List.of(
                List.of("b", "3", "3", "14.33", "10", "20", "3", "2.00", "1", "3"),
                List.of("a", "2", "0", "", "", "", "2", "3.00", "2", "4")), summary.rows());
    }

    private void selectsRowsByCellsInOrder() {
        var table = new ResultTable(List.of("scenario", "nodes", "loss"), List.of(
                List.of("a", "3", "0"),
                List.of("b", "3", "0"),
                List.of("a", "5", "0"),
                List.of("a", "3", "100")));
        assertEquals(List.of(List.of("a", "3", "0"), List.of("a", "3", "100")),
                table.rowsWhere(java.util.Map.of("scenario", "a", "nodes", "3")).rows());
        assertEquals(table.columns(), table.rowsWhere(java.util.Map.of("scenario", "a")).columns());
        assertEquals(List.of(List.of("a", "5", "0")),
                table.rowsWhere(java.util.Map.of("nodes", "5", "loss", "0")).rows());
        // No conditions select every row; no match selects none; an unknown column fails.
        assertEquals(table, table.rowsWhere(java.util.Map.of()));
        assertEquals(List.of(), table.rowsWhere(java.util.Map.of("scenario", "c")).rows());
        assertThrows(IllegalArgumentException.class, () -> table.rowsWhere(java.util.Map.of("seed", "1")));
    }

    private void rejectsRaggedTablesAndUnknownColumns() {
        assertThrows(IllegalArgumentException.class, () -> new ResultTable(List.of("a", "b"), List.of(List.of("1"))));
        assertThrows(IllegalArgumentException.class, () -> new ResultTable(List.of("a", "a"), List.of()));
        assertThrows(IllegalArgumentException.class, () -> new ResultTable(List.of(), List.of()));
        var table = new ResultTable(List.of("a"), List.of(List.of("x")));
        assertThrows(IllegalArgumentException.class, () -> table.column("b"));
        assertThrows(IllegalArgumentException.class, () -> table.summary(List.of("a"), List.of("b")));
        assertThrows(NumberFormatException.class, () -> table.summary(List.of(), List.of("a")));
    }
}
