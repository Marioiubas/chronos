package chronos.experiment;

import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.OptionalInt;
import java.util.Set;
import java.util.TreeSet;
import java.util.stream.Collectors;

/**
 * What to run and what to chart (ADR-0011), in the line-based {@value #SCHEMA} format:
 *
 * <pre>
 * # chronos-experiment/1 name=majority-partition
 * scenario partition-minority-leader
 * cluster nodes=7 timeout=20-40 heartbeat=8 latency=2
 * seeds 1-20
 * conditions jitter=0 loss=0
 * chart accepted_not_applied
 * series available
 * metrics clients
 * metrics reads
 * metrics transfers
 * metrics snapshots
 * </pre>
 *
 * The runs are every scenario, then every cluster, then every conditions line, then every
 * seed, in that order. Scenario names are resolved by the runner, not here. {@code series}
 * lines (ADR-0014), {@code cluster} lines (ADR-0015), and {@code metrics} lines are optional:
 * a plan without them means what it meant before, and without {@code cluster} lines each
 * scenario runs on its own cluster. Either every {@code cluster} line names a latency or none
 * does (ADR-0017), and likewise regions (ADR-0035), a snapshot threshold (ADR-0020), a session timeout (ADR-0023), a
 * bound on open sessions (ADR-0030), a bandwidth, and a snapshot chunk (ADR-0034), and a disk (ADR-0038); a cluster's
 * bandwidth joins each run's network conditions. A {@code conditions} line may end
 * with {@code drift=D}, the clock drift of every server (ADR-0029); either every conditions line
 * names one or none does. Each {@code metrics} line adds
 * one optional {@link Metric.Group}: clients (ADR-0016), reads (ADR-0018), transfers (ADR-0019), snapshots
 * (ADR-0020), membership (ADR-0021), sessions and load (ADR-0022), expiry (ADR-0023), lease (ADR-0024),
 * rounds (ADR-0027), fifo (ADR-0028), clocks (ADR-0029), retention (ADR-0030), sizes (ADR-0034), places
 * (ADR-0035), seen (ADR-0036), or disk (ADR-0038); only a plan that measures a
 * group may chart its metrics.
 */
public record ExperimentPlan(String name, List<String> scenarios, List<Long> seeds,
        List<Variation> variations, List<Metric> charts, List<Series> series, List<ClusterShape> clusters,
        Set<Metric.Group> measured) {
    public static final String SCHEMA = "chronos-experiment/1";
    /** An upper bound that keeps a mistyped range from running for hours. */
    public static final int MAX_SEEDS = 10_000;

    /**
     * The network conditions of one group of runs, without the seed: jitter, loss, and since ADR-0029 the
     * clock drift of every server, when the line names one.
     */
    public record Variation(long jitter, int loss, OptionalInt drift) {
        /** The identity column after {@code loss} when the plan's conditions name a drift (ADR-0029). */
        public static final String DRIFT_COLUMN = "drift";

        public Variation {
            Objects.requireNonNull(drift, "drift");
            // Validate through the type that will use the values.
            new NetworkConditions(0, jitter, loss, drift.orElse(0));
        }

        /** Conditions without a drift, as before ADR-0029. */
        public Variation(long jitter, int loss) {
            this(jitter, loss, OptionalInt.empty());
        }

        /** The conditions of one run; a drift the line does not name is 0. */
        public NetworkConditions withSeed(long seed) {
            return new NetworkConditions(seed, jitter, loss, drift.orElse(0));
        }

        /**
         * The plan text after {@code conditions}, for example {@code jitter=1 loss=50} or
         * {@code jitter=1 loss=50 drift=300}.
         */
        public String format() {
            return "jitter=" + jitter + " loss=" + loss + (drift.isPresent() ? " drift=" + drift.getAsInt() : "");
        }

        /** As a record prints, but without the drift when the line names none, as before ADR-0029. */
        @Override
        public String toString() {
            return "Variation[jitter=" + jitter + ", loss=" + loss
                    + (drift.isPresent() ? ", drift=" + drift.getAsInt() : "") + "]";
        }
    }

    /** One run of the plan; without a cluster it runs on the scenario's own. */
    public record RunSpec(String scenario, Optional<ClusterShape> cluster, long seed, Variation variation) {
        public RunSpec {
            Objects.requireNonNull(cluster, "cluster");
        }

        /** The conditions of this run: its line's and its seed, with its cluster's bandwidth if it names one (ADR-0034). */
        public NetworkConditions conditions() {
            NetworkConditions conditions = variation.withSeed(seed);
            return cluster.isPresent() ? cluster.get().applyTo(conditions) : conditions;
        }
    }

    public ExperimentPlan {
        if (!name.matches("[a-z0-9]+(-[a-z0-9]+)*")) {
            throw new IllegalArgumentException("A plan name is lowercase words joined by hyphens: " + name);
        }
        scenarios = List.copyOf(scenarios);
        seeds = List.copyOf(seeds);
        variations = List.copyOf(variations);
        charts = List.copyOf(charts);
        series = List.copyOf(series);
        clusters = List.copyOf(clusters);
        requireDistinctAndPresent("scenario", scenarios);
        requireDistinctAndPresent("seed", seeds);
        requireDistinctAndPresent("conditions", variations);
        if (new TreeSet<>(charts).size() != charts.size()) {
            throw new IllegalArgumentException("Each chart metric may appear once");
        }
        if (new TreeSet<>(series).size() != series.size()) {
            throw new IllegalArgumentException("Each series may appear once");
        }
        if (clusters.stream().distinct().count() != clusters.size()) {
            throw new IllegalArgumentException("Each cluster may appear once");
        }
        if (clusters.stream().map(cluster -> cluster.latency().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a latency or none does");
        }
        if (clusters.stream().map(cluster -> cluster.regions().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names regions or none does");
        }
        if (clusters.stream().map(cluster -> cluster.snapshot().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a snapshot threshold or none does");
        }
        if (variations.stream().map(variation -> variation.drift().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every conditions line names a drift or none does");
        }
        if (clusters.stream().map(cluster -> cluster.expiry().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a session timeout or none does");
        }
        if (clusters.stream().map(cluster -> cluster.maxSessions().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a bound on open sessions or none does");
        }
        if (clusters.stream().map(cluster -> cluster.bandwidth().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a bandwidth or none does");
        }
        if (clusters.stream().map(cluster -> cluster.chunk().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a snapshot chunk or none does");
        }
        if (clusters.stream().map(cluster -> cluster.disk().isPresent()).distinct().count() > 1) {
            throw new IllegalArgumentException("Either every cluster line names a disk or none does");
        }
        measured = Set.copyOf(measured);
        if (measured.contains(Metric.Group.RUN)) {
            throw new IllegalArgumentException("Run metrics are always measured; only the optional groups are listed");
        }
        for (Metric metric : charts) {
            if (metric.group() != Metric.Group.RUN && !measured.contains(metric.group())) {
                throw new IllegalArgumentException("Charting " + metric.column() + " needs the line metrics "
                        + metric.group().label());
            }
        }
        for (long seed : seeds) {
            if (seed < 0) {
                throw new IllegalArgumentException("Seeds are non-negative");
            }
        }
    }

    /** A plan that measures no optional group, as before ADR-0016. */
    public ExperimentPlan(String name, List<String> scenarios, List<Long> seeds, List<Variation> variations,
            List<Metric> charts, List<Series> series, List<ClusterShape> clusters) {
        this(name, scenarios, seeds, variations, charts, series, clusters, Set.of());
    }

    /** A plan without {@code cluster} lines, as before ADR-0015. */
    public ExperimentPlan(String name, List<String> scenarios, List<Long> seeds, List<Variation> variations,
            List<Metric> charts, List<Series> series) {
        this(name, scenarios, seeds, variations, charts, series, List.of());
    }

    /** A plan without {@code series} or {@code cluster} lines, as before ADR-0014. */
    public ExperimentPlan(String name, List<String> scenarios, List<Long> seeds, List<Variation> variations,
            List<Metric> charts) {
        this(name, scenarios, seeds, variations, charts, List.of());
    }

    /** True when the plan measures this group's metrics; run metrics always. */
    public boolean measures(Metric.Group group) {
        return group == Metric.Group.RUN || measured.contains(group);
    }

    /**
     * True when the plan's conditions lines name a clock drift (ADR-0029), which adds a {@code drift} column.
     * Either every line names one or none does, and a plan has at least one line.
     */
    public boolean namesDrift() {
        return variations.getFirst().drift().isPresent();
    }

    /**
     * The identity columns the plan's clusters add after {@code scenario}: none without
     * {@code cluster} lines, otherwise {@link ClusterShape#columns()}, the same for every line.
     */
    public List<String> clusterColumns() {
        return clusters.isEmpty() ? List.of() : clusters.getFirst().columns();
    }

    /** Every run in plan order: scenarios, then clusters (if any), then conditions, then seeds. */
    public List<RunSpec> runs() {
        List<Optional<ClusterShape>> shapes = clusters.isEmpty() ? List.of(Optional.empty())
                : clusters.stream().map(Optional::of).toList();
        var runs = new ArrayList<RunSpec>();
        for (String scenario : scenarios) {
            for (Optional<ClusterShape> shape : shapes) {
                for (Variation variation : variations) {
                    for (long seed : seeds) {
                        runs.add(new RunSpec(scenario, shape, seed, variation));
                    }
                }
            }
        }
        return List.copyOf(runs);
    }

    /** The plan as text, with seeds written as ranges where they are consecutive. */
    public String format() {
        var text = new StringBuilder("# " + SCHEMA + " name=" + name + "\n");
        scenarios.forEach(scenario -> text.append("scenario ").append(scenario).append('\n'));
        clusters.forEach(cluster -> text.append("cluster ").append(cluster.format()).append('\n'));
        text.append("seeds ").append(ranges(seeds)).append('\n');
        variations.forEach(variation -> text.append("conditions ").append(variation.format()).append('\n'));
        charts.forEach(metric -> text.append("chart ").append(metric.column()).append('\n'));
        series.forEach(line -> text.append("series ").append(line.column()).append('\n'));
        for (Metric.Group group : Metric.Group.values()) {
            if (measured.contains(group)) {
                text.append("metrics ").append(group.label()).append('\n');
            }
        }
        return text.toString();
    }

    /** Reads a plan; blank lines and {@code #} comments after the header are ignored. */
    public static ExperimentPlan parse(String text) {
        String name = null;
        var scenarios = new ArrayList<String>();
        List<Long> seeds = null;
        var variations = new ArrayList<Variation>();
        var charts = new ArrayList<Metric>();
        var series = new ArrayList<Series>();
        var clusters = new ArrayList<ClusterShape>();
        var measured = EnumSet.noneOf(Metric.Group.class);
        List<String> lines = text.replace("\r\n", "\n").lines().toList();
        for (int i = 0; i < lines.size(); i++) {
            String line = lines.get(i);
            try {
                if (name == null) {
                    if (!line.isBlank()) {
                        name = parseHeader(line);
                    }
                    continue;
                }
                if (line.isBlank() || line.startsWith("#")) {
                    continue;
                }
                String[] parts = line.split(" ", 2);
                String argument = parts.length == 2 ? parts[1] : "";
                switch (parts[0]) {
                    case "scenario" -> scenarios.add(requireToken(argument, "scenario NAME"));
                    case "seeds" -> {
                        if (seeds != null) {
                            throw new IllegalArgumentException("Only one seeds line is allowed");
                        }
                        seeds = parseSeeds(argument);
                    }
                    case "conditions" -> variations.add(parseVariation(argument));
                    case "chart" -> charts.add(Metric.parse(requireToken(argument, "chart METRIC")));
                    case "series" -> series.add(Series.parse(requireToken(argument, "series NAME")));
                    case "cluster" -> clusters.add(ClusterShape.parse(argument));
                    case "metrics" -> {
                        Metric.Group group = parseGroup(argument);
                        if (!measured.add(group)) {
                            throw new IllegalArgumentException("Only one metrics " + argument + " line is allowed");
                        }
                    }
                    default -> throw new IllegalArgumentException("Unknown directive " + parts[0]);
                }
            } catch (IllegalArgumentException invalid) {
                throw new IllegalArgumentException("Line " + (i + 1) + ": " + invalid.getMessage(), invalid);
            }
        }
        if (name == null) {
            throw new IllegalArgumentException("Missing the " + SCHEMA + " header");
        }
        if (seeds == null) {
            throw new IllegalArgumentException("Missing the seeds line, for example seeds 1-20");
        }
        return new ExperimentPlan(name, scenarios, seeds, variations, charts, series, clusters, measured);
    }

    /** An optional group by its label; the run metrics are not optional. */
    private static Metric.Group parseGroup(String label) {
        for (Metric.Group group : Metric.Group.values()) {
            if (group != Metric.Group.RUN && group.label().equals(label)) {
                return group;
            }
        }
        throw new IllegalArgumentException("Expected " + EnumSet.complementOf(EnumSet.of(Metric.Group.RUN)).stream()
                .map(group -> "metrics " + group.label()).collect(Collectors.joining(", ")));
    }

    private static String parseHeader(String line) {
        String prefix = "# " + SCHEMA + " name=";
        if (!line.startsWith(prefix) || line.substring(prefix.length()).contains(" ")) {
            throw new IllegalArgumentException("Expected the header " + prefix + "NAME");
        }
        return line.substring(prefix.length());
    }

    private static String requireToken(String argument, String usage) {
        if (argument.isEmpty() || argument.contains(" ")) {
            throw new IllegalArgumentException("Expected " + usage);
        }
        return argument;
    }

    /** {@code 1-5,9,12-13}: ranges and single seeds, ascending and without overlaps. */
    private static List<Long> parseSeeds(String argument) {
        var seeds = new ArrayList<Long>();
        for (String part : argument.split(",", -1)) {
            String[] bounds = part.split("-", -1);
            if (bounds.length > 2 || part.isEmpty()) {
                throw new IllegalArgumentException("Expected seeds like 1-20 or 1,4,9 but got " + argument);
            }
            long from = Long.parseLong(bounds[0]);
            long to = bounds.length == 2 ? Long.parseLong(bounds[1]) : from;
            if (to < from) {
                throw new IllegalArgumentException("A seed range must not run backwards: " + part);
            }
            for (long seed = from; seed <= to; seed++) {
                if (!seeds.isEmpty() && seed <= seeds.getLast()) {
                    throw new IllegalArgumentException("Seeds must be ascending without repeats: " + argument);
                }
                seeds.add(seed);
                if (seeds.size() > MAX_SEEDS) {
                    throw new IllegalArgumentException("At most " + MAX_SEEDS + " seeds per plan");
                }
            }
        }
        return seeds;
    }

    /** {@code jitter=J loss=L}, and since ADR-0029 optionally {@code drift=D} after them. */
    private static Variation parseVariation(String argument) {
        String[] pairs = argument.split(" ");
        if (pairs.length < 2 || pairs.length > 3 || !pairs[0].startsWith("jitter=") || !pairs[1].startsWith("loss=")
                || (pairs.length == 3 && !pairs[2].startsWith("drift="))) {
            throw new IllegalArgumentException("Expected conditions jitter=TICKS loss=PER_MILLE [drift=PER_MILLE]");
        }
        OptionalInt drift = pairs.length == 3
                ? OptionalInt.of(Integer.parseInt(pairs[2].substring("drift=".length()))) : OptionalInt.empty();
        return new Variation(Long.parseLong(pairs[0].substring("jitter=".length())),
                Integer.parseInt(pairs[1].substring("loss=".length())), drift);
    }

    private static String ranges(List<Long> seeds) {
        var parts = new ArrayList<String>();
        int start = 0;
        for (int i = 1; i <= seeds.size(); i++) {
            if (i == seeds.size() || seeds.get(i) != seeds.get(i - 1) + 1) {
                long from = seeds.get(start);
                long to = seeds.get(i - 1);
                parts.add(from == to ? Long.toString(from) : from + "-" + to);
                start = i;
            }
        }
        return String.join(",", parts);
    }

    private static <T> void requireDistinctAndPresent(String what, List<T> values) {
        if (values.isEmpty()) {
            throw new IllegalArgumentException("A plan needs at least one " + what + " line");
        }
        for (int i = 0; i < values.size(); i++) {
            if (values.indexOf(values.get(i)) != i) {
                throw new IllegalArgumentException("Repeated " + what + ": " + values.get(i));
            }
        }
    }
}
