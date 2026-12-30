package dev.ugnstudios.probe;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;
import javax.imageio.ImageIO;

/** Original offline fixture, compiled as Java25 classfile version69. No game code. */
public final class UgnRuntimeFixture {
    private static final ScopedValue<String> VALUE = ScopedValue.newInstance();
    private record Result(String text, int number) { }

    public static void main(String[] args) throws Exception {
        if (Runtime.version().feature() != 25 || args.length != 1) throw new IllegalArgumentException("Java25 required");
        Path outputPath = Path.of(args[0]).toAbsolutePath().normalize();
        Path privateHome = outputPath.getParent();
        if (!Files.isSameFile(Path.of(System.getProperty("user.home")), privateHome)
                || !Files.isSameFile(Path.of(System.getProperty("java.io.tmpdir")), privateHome))
            throw new IllegalStateException("The Java home/temp properties are not private fixture storage");
        Result result = ScopedValue.where(VALUE, "ugn-runtime-fixture")
            .call(() -> new Result(VALUE.get(), 6 * 7));
        // Original generated pixels/data only: exercise the headless image and
        // ZIP native paths used by exporters without any licensed game files.
        BufferedImage image = new BufferedImage(1, 1, BufferedImage.TYPE_INT_ARGB);
        image.setRGB(0, 0, 0xff123456);
        ByteArrayOutputStream png = new ByteArrayOutputStream();
        if (!ImageIO.write(image, "png", png)
                || ImageIO.read(new ByteArrayInputStream(png.toByteArray())).getRGB(0, 0) != 0xff123456)
            throw new IllegalStateException("Headless image roundtrip failed");
        ByteArrayOutputStream zipped = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(zipped)) {
            zip.putNextEntry(new ZipEntry("fixture.txt"));
            zip.write("original UTF-8: \u20ac\u2603".getBytes(StandardCharsets.UTF_8));
            zip.closeEntry();
        }
        try (ZipInputStream zip = new ZipInputStream(new ByteArrayInputStream(zipped.toByteArray()))) {
            if (!zip.getNextEntry().getName().equals("fixture.txt")
                    || !new String(zip.readAllBytes(), StandardCharsets.UTF_8).equals("original UTF-8: \u20ac\u2603"))
                throw new IllegalStateException("ZIP UTF-8 roundtrip failed");
        }
        String output = "UGN_JAVA25_FIXTURE_OK\n" + result.text() + "\n" + result.number() + "\n";
        Files.writeString(outputPath, output, StandardCharsets.UTF_8);
        System.out.print("UGN_JAVA25_FIXTURE_OK\n");
        // This must terminate only the child JVM, leaving the Android probe UI.
        System.exit(0);
    }
}
