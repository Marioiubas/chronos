package chronos.ui;

import java.awt.Component;
import java.awt.Container;
import java.awt.Dimension;
import java.awt.Insets;
import java.awt.LayoutManager;

/**
 * The toolbar's layout: its components left to right at their preferred sizes, each row's components centred on the
 * row, exactly where a left-aligned {@link java.awt.FlowLayout} with the same gaps puts them, and wrapped onto another
 * row where that layout wraps them at the container's width. Unlike {@code FlowLayout}, its preferred height counts
 * those rows, so a container that gives it its preferred height ({@code BorderLayout.NORTH} does) shows every row:
 * when the clock label grows (a label revalidates when its text changes), the toolbar grows by a row instead of
 * hiding its last button below its first row. Its preferred width is {@code FlowLayout}'s, one row as wide as all its
 * components; before the container has a width (before the first pack) its preferred height is one row's, so a window
 * packed at t=0 keeps its size.
 */
final class ToolbarLayout implements LayoutManager {
    private final int hgap;
    private final int vgap;

    /** Gaps between components and around the rows, as {@code new FlowLayout(FlowLayout.LEFT, hgap, vgap)} has them. */
    ToolbarLayout(int hgap, int vgap) {
        if (hgap < 0 || vgap < 0) {
            throw new IllegalArgumentException("Gaps are not negative: " + hgap + ", " + vgap);
        }
        this.hgap = hgap;
        this.vgap = vgap;
    }

    @Override
    public void addLayoutComponent(String name, Component component) {}

    @Override
    public void removeLayoutComponent(Component component) {}

    @Override
    public Dimension preferredLayoutSize(Container target) {
        return size(target, true);
    }

    @Override
    public Dimension minimumLayoutSize(Container target) {
        return size(target, false);
    }

    @Override
    public void layoutContainer(Container target) {
        synchronized (target.getTreeLock()) {
            arrange(target, true, true);
        }
    }

    /** One row as wide as every component; as tall as the rows they take at the container's width, if it has one. */
    private Dimension size(Container target, boolean preferred) {
        synchronized (target.getTreeLock()) {
            int width = 0;
            int tallest = 0;
            boolean first = true;
            for (Component component : target.getComponents()) {
                if (component.isVisible()) {
                    Dimension size = preferred ? component.getPreferredSize() : component.getMinimumSize();
                    width += (first ? 0 : hgap) + size.width;
                    tallest = Math.max(tallest, size.height);
                    first = false;
                }
            }
            Insets insets = target.getInsets();
            int rows = target.getWidth() > 0 ? arrange(target, false, preferred) : tallest + 2 * vgap;
            return new Dimension(width + insets.left + insets.right + 2 * hgap, rows + insets.top + insets.bottom);
        }
    }

    /**
     * Walks the visible components in order and wraps them where {@code FlowLayout} does: a component starts a new row
     * when the row holds one already and the component's right edge, not counting the gap before it, would pass the
     * width inside the insets and the outer gaps. Places them if {@code place}; returns the rows' height with the gaps
     * above, between, and below them.
     */
    private int arrange(Container target, boolean place, boolean preferred) {
        Insets insets = target.getInsets();
        int available = target.getWidth() - (insets.left + insets.right + 2 * hgap);
        Component[] components = target.getComponents();
        int x = 0;
        int y = vgap;
        int rowHeight = 0;
        int start = 0;
        for (int i = 0; i < components.length; i++) {
            Component component = components[i];
            if (!component.isVisible()) {
                continue;
            }
            Dimension size = preferred ? component.getPreferredSize() : component.getMinimumSize();
            if (place) {
                component.setSize(size.width, size.height);
            }
            if (x == 0 || x + size.width <= available) {
                x += (x > 0 ? hgap : 0) + size.width;
                rowHeight = Math.max(rowHeight, size.height);
            } else {
                if (place) {
                    placeRow(components, start, i, insets.left + hgap, insets.top + y, rowHeight);
                }
                x = size.width;
                y += rowHeight + vgap;
                rowHeight = size.height;
                start = i;
            }
        }
        if (place) {
            placeRow(components, start, components.length, insets.left + hgap, insets.top + y, rowHeight);
        }
        return y + rowHeight + vgap;
    }

    /** Places one row's components from {@code x}, each centred on the row's height, a gap apart. */
    private void placeRow(Component[] components, int from, int to, int x, int y, int rowHeight) {
        for (int i = from; i < to; i++) {
            Component component = components[i];
            if (component.isVisible()) {
                component.setLocation(x, y + (rowHeight - component.getHeight()) / 2);
                x += component.getWidth() + hgap;
            }
        }
    }
}
