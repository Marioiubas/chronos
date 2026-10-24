package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A leader held a client's write back until the write it names reaches its log (ADR-0028). The
 * request names its predecessor ({@link RequestId#predecessor()}); it prints as
 * {@code RequestHeld[request=n6#5, floor=3, after=4]}.
 */
public record RequestHeld(RequestId request) implements Observation {
    public RequestHeld {
        Objects.requireNonNull(request, "request");
        if (request.after() == 0) {
            throw new IllegalArgumentException("Only a write that names the one before it is held: " + request);
        }
    }
}
