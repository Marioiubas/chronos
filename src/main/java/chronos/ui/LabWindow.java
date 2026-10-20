package chronos.ui;

import javax.swing.JFrame;
import javax.swing.WindowConstants;

/** Puts a {@link LabPanel} in a frame; only for machines with a display. */
public final class LabWindow {
    private LabWindow() {}

    /** Opens the laboratory window. Call on the Event Dispatch Thread. */
    public static JFrame open(LabController controller) {
        var frame = new JFrame("Chronos laboratory");
        frame.setDefaultCloseOperation(WindowConstants.DISPOSE_ON_CLOSE);
        frame.setContentPane(new LabPanel(controller).component());
        frame.pack();
        frame.setLocationByPlatform(true);
        frame.setVisible(true);
        return frame;
    }
}
