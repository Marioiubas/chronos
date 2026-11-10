package chronos.ui;

import java.awt.Dimension;
import java.awt.GraphicsEnvironment;
import java.awt.Rectangle;
import java.util.Optional;
import javax.swing.JFrame;
import javax.swing.WindowConstants;

/** Puts a {@link LabPanel} in a frame; only for machines with a display. */
public final class LabWindow {
    private LabWindow() {}

    /**
     * Opens the laboratory window. Call on the Event Dispatch Thread. A packed frame larger than the screen's usable
     * area is clamped to it, at its corner (ADR-0037); the cluster canvas takes the difference.
     */
    public static JFrame open(LabController controller) {
        var frame = new JFrame("Chronos laboratory");
        frame.setDefaultCloseOperation(WindowConstants.DISPOSE_ON_CLOSE);
        frame.setContentPane(new LabPanel(controller).component());
        frame.pack();
        clamped(frame.getSize(), GraphicsEnvironment.getLocalGraphicsEnvironment().getMaximumWindowBounds())
                .ifPresentOrElse(frame::setBounds, () -> frame.setLocationByPlatform(true));
        frame.setVisible(true);
        return frame;
    }

    /** The bounds of a frame of size {@code packed} that does not fit {@code usable}: the smaller size, at its corner. */
    static Optional<Rectangle> clamped(Dimension packed, Rectangle usable) {
        if (packed.width <= usable.width && packed.height <= usable.height) {
            return Optional.empty();
        }
        return Optional.of(new Rectangle(usable.x, usable.y, Math.min(packed.width, usable.width),
                Math.min(packed.height, usable.height)));
    }
}
