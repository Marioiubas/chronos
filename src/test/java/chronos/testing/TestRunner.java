package chronos.testing;

import chronos.core.SimTimeTest;
import chronos.simulation.DeterministicSchedulerTest;
import java.util.ArrayList;

/** Explicitly registered, dependency-free test suites; nonzero exit on any failure. */
public final class TestRunner {
    private TestRunner() {}

    public static void main(String[] args) {
        var cases = new ArrayList<TestSupport.TestCase>();
        cases.addAll(SimTimeTest.cases());
        cases.addAll(DeterministicSchedulerTest.cases());
        if (cases.isEmpty()) {
            throw new IllegalStateException("No tests registered");
        }
        int failed = 0;
        for (var test : cases) {
            try {
                test.body().run();
                System.out.println("PASS " + test.name());
            } catch (Throwable failure) {
                failed++;
                System.err.println("FAIL " + test.name());
                failure.printStackTrace(System.err);
            }
        }
        System.out.printf("Tests: %d passed, %d failed, %d total%n",
                cases.size() - failed, failed, cases.size());
        if (failed != 0) {
            System.exit(1);
        }
    }
}
