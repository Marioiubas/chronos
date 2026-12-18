import java.awt.image.BufferedImage;
import java.io.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.zip.*;
import javax.imageio.ImageIO;

/** Checks PNG files written by the Rust port with the JDK's own decoders, independently of the Rust decoder. */
public class PngCheck {
    public static void main(String[] args) throws Exception {
        int ok = 0;
        for (String name : args) {
            byte[] file = Files.readAllBytes(Path.of(name));
            DataInputStream in = new DataInputStream(new ByteArrayInputStream(file));
            byte[] sig = new byte[8]; in.readFully(sig);
            if (!Arrays.equals(sig, new byte[]{(byte)137,80,78,71,13,10,26,10})) throw new IllegalStateException(name + ": signature");
            ByteArrayOutputStream idat = new ByteArrayOutputStream();
            int width = 0, height = 0, chunks = 0, idats = 0;
            while (true) {
                int length = in.readInt();
                byte[] type = new byte[4]; in.readFully(type);
                byte[] data = new byte[length]; in.readFully(data);
                int crc = in.readInt();
                CRC32 c = new CRC32(); c.update(type); c.update(data);
                if ((int) c.getValue() != crc) throw new IllegalStateException(name + ": CRC of " + new String(type));
                chunks++;
                String t = new String(type, "US-ASCII");
                if (t.equals("IHDR")) { DataInputStream h = new DataInputStream(new ByteArrayInputStream(data)); width = h.readInt(); height = h.readInt();
                    if (data[8] != 8 || data[9] != 2) throw new IllegalStateException(name + ": not 8-bit RGB"); }
                if (t.equals("IDAT")) { idat.write(data); idats++; }
                if (t.equals("IEND")) break;
            }
            if (in.available() != 0) throw new IllegalStateException(name + ": bytes after IEND");
            byte[] zlib = idat.toByteArray();
            Inflater inflater = new Inflater(true);
            inflater.setInput(zlib, 2, zlib.length - 6);
            int stride = 1 + 3 * width;
            byte[] raw = new byte[stride * height];
            int got = inflater.inflate(raw);
            if (got != raw.length || !inflater.finished()) throw new IllegalStateException(name + ": inflated " + got + " of " + raw.length);
            Adler32 adler = new Adler32(); adler.update(raw);
            int stored = ((zlib[zlib.length-4]&255)<<24)|((zlib[zlib.length-3]&255)<<16)|((zlib[zlib.length-2]&255)<<8)|(zlib[zlib.length-1]&255);
            if ((int) adler.getValue() != stored) throw new IllegalStateException(name + ": Adler-32");
            BufferedImage image = ImageIO.read(new ByteArrayInputStream(file));
            if (image.getWidth() != width || image.getHeight() != height) throw new IllegalStateException(name + ": ImageIO size");
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            for (int y = 0; y < height; y++) {
                if (raw[y * stride] != 0) throw new IllegalStateException(name + ": filter " + raw[y * stride]);
                for (int x = 0; x < width; x++) {
                    int i = y * stride + 1 + 3 * x;
                    int expected = ((raw[i]&255)<<16)|((raw[i+1]&255)<<8)|(raw[i+2]&255);
                    int seen = image.getRGB(x, y) & 0xFFFFFF;
                    if (seen != expected) throw new IllegalStateException(name + ": pixel " + x + "," + y);
                }
                sha.update(raw, y * stride + 1, 3 * width);
            }
            System.out.printf("ok %s %dx%d chunks=%d idat=%d pixels-sha256=%s%n", Path.of(name).getFileName(), width, height, chunks, idats, HexFormat.of().formatHex(sha.digest()));
            ok++;
        }
        System.out.println(ok + " PNG files decoded by ImageIO and Inflater with matching CRC-32, Adler-32 and pixels");
    }
}
