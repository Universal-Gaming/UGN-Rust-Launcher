package com.ugnstudios.worlds;

import org.json.JSONObject;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InterruptedIOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

import static org.junit.Assert.*;

public final class ResourceArchiveTest {
    @Rule public TemporaryFolder temporary = new TemporaryFolder();

    private static byte[] text(String value) { return value.getBytes(StandardCharsets.UTF_8); }

    private static byte[] zipped(Map<String, byte[]> files) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(bytes)) {
            for (Map.Entry<String, byte[]> item : files.entrySet()) {
                zip.putNextEntry(new ZipEntry(item.getKey()));
                zip.write(item.getValue());
                zip.closeEntry();
            }
        }
        return bytes.toByteArray();
    }

    private static String sha(byte[] bytes) throws Exception {
        StringBuilder result = new StringBuilder();
        for (byte b : MessageDigest.getInstance("SHA-256").digest(bytes)) result.append(String.format("%02x", b & 255));
        return result.toString();
    }

    // Synthetic data exercises import publication, not real licensed assets or gameplay.
    private static Map<String, byte[]> fixture() throws Exception {
        Map<String, byte[]> files = new LinkedHashMap<>();
        for (String name : ResourceArchive.CORE) files.put("26.3/" + name, text("{}"));
        JSONObject header = new JSONObject().put("schema", 7).put("minecraft", "26.3")
            .put("client_sha256", "4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d")
            .put("server_sha256", "a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6")
            .put("facts_sha256", sha(text("{}"))).put("block_tags_sha256", sha(text("{}")))
            .put("model_states_sha256", sha(text("{}"))).put("collision_sha256", sha(text("{}")));
        for (String category : new String[] {"health_files_sha256", "motion_files_sha256", "render_files_sha256"})
            header.put(category, new JSONObject().put("attributes.json", sha(text("{}"))));
        files.put("26.3/horizon-resources.json", text(header.toString()));
        files.put("26.3/horizon-prepare.json", text("{\"output_version\":5}"));
        for (String path : new String[] {"assets/minecraft/font/unifont.zip", "assets/pack.mcmeta", "assets/minecraft/sounds.json", "assets/minecraft/resourcepacks/programmer_art.zip", "assets/minecraft/resourcepacks/high_contrast.zip", "assets/minecraft/textures/gui/title/background/panorama_overlay.png"})
            files.put("26.3/" + path, text("fixture"));
        for (int face = 0; face < 6; face++) {
            ByteBuffer png = ByteBuffer.allocate(24);
            png.putLong(0x89504e470d0a1a0aL).putInt(13).putInt(0x49484452).putInt(2).putInt(2);
            files.put("26.3/assets/minecraft/textures/gui/title/background/panorama_" + face + ".png", png.array());
        }
        return files;
    }

    private static void writePrepared(File root, Map<String, byte[]> files) throws IOException {
        for (Map.Entry<String, byte[]> item : files.entrySet()) {
            File path = new File(root, item.getKey().substring("26.3/".length()));
            Files.createDirectories(path.getParentFile().toPath());
            Files.write(path.toPath(), item.getValue());
        }
    }

    private static Map<String, byte[]> replacement() throws Exception {
        Map<String, byte[]> files = fixture();
        byte[] facts = text("{\"original_fixture\":2}");
        files.put("26.3/facts.json", facts);
        JSONObject header = new JSONObject(new String(files.get("26.3/horizon-resources.json"), StandardCharsets.UTF_8));
        files.put("26.3/horizon-resources.json", text(header.put("facts_sha256", sha(facts)).toString()));
        return files;
    }

    private static int backups(File home) {
        return new File(home, "resources").listFiles((dir, name) -> name.startsWith(".previous-")).length;
    }

    @Test public void preparedDirectoryPublishesAndPreservesSeparatePrivateData() throws Exception {
        File home = temporary.newFolder("prepared-files");
        File accounts = new File(home, "accounts.json");
        File world = new File(home, "game/saves/original-world/data.marker");
        Files.createDirectories(world.getParentFile().toPath());
        Files.write(accounts.toPath(), text("private account marker"));
        Files.write(world.toPath(), text("private world marker"));
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
        File staging = stage.directory();
        Map<String, byte[]> newer = replacement();
        writePrepared(staging, newer);
        AtomicInteger checks = new AtomicInteger();
        ResourceArchive.publishPrepared(stage, () -> checks.incrementAndGet());
        assertEquals(2, checks.get());
        assertTrue(ResourceArchive.ready(home));
        assertArrayEquals(newer.get("26.3/facts.json"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
        assertArrayEquals(text("private account marker"), Files.readAllBytes(accounts.toPath()));
        assertArrayEquals(text("private world marker"), Files.readAllBytes(world.toPath()));
        assertFalse(staging.exists());
        assertEquals(0, backups(home));
        try { stage.directory(); fail("A consumed preparation remained writable through its handle"); }
        catch (IOException expected) { }
    }

    @Test public void damagedPreparedDirectoryNeverReachesPublicationCheck() throws Exception {
        File home = temporary.newFolder("damaged-prepared-files");
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
        File staging = stage.directory();
        writePrepared(staging, fixture());
        Files.write(new File(staging, "facts.json").toPath(), text("damaged original fixture"));
        AtomicInteger checks = new AtomicInteger();
        AtomicInteger gates = new AtomicInteger();
        try { ResourceArchive.publishPrepared(stage, () -> checks.incrementAndGet(), action -> { gates.incrementAndGet(); action.run(); }); fail("Damaged resources were published"); }
        catch (IOException expected) { }
        assertEquals(0, checks.get());
        assertEquals("Damaged tree validation entered the identity transaction", 0, gates.get());
        assertTrue(ResourceArchive.ready(home));
        assertArrayEquals(text("{}"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
        assertFalse(staging.exists());
        assertEquals(0, backups(home));
    }

    @Test public void finalRenameSerializesInvalidationAndCleanupRunsAfterAuthorityRelease() throws Exception {
        File home = temporary.newFolder("guarded-resource-files");
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
        Map<String, byte[]> newer = replacement();
        writePrepared(stage.directory(), newer);
        Object authority = new Object();
        AtomicBoolean current = new AtomicBoolean(true);
        CountDownLatch gateEntered = new CountDownLatch(1), commitAllowed = new CountDownLatch(1);
        CountDownLatch invalidationAttempted = new CountDownLatch(1), invalidated = new CountDownLatch(1);
        ExecutorService threads = Executors.newFixedThreadPool(2);
        try {
            Future<?> publication = threads.submit(() -> {
                try {
                    ResourceArchive.publishPrepared(stage, () -> {
                        if (!current.get()) throw new IOException("Original fixture owner changed");
                    }, action -> {
                        synchronized (authority) {
                            if (!current.get()) throw new IOException("Original fixture owner changed");
                            gateEntered.countDown();
                            try {
                                if (!commitAllowed.await(5, TimeUnit.SECONDS)) throw new IOException("Original fixture commit was not released");
                            } catch (InterruptedException canceled) {
                                Thread.currentThread().interrupt(); throw new InterruptedIOException("Original fixture canceled");
                            }
                            action.run();
                            assertEquals("Recursive backup cleanup ran inside the authority", 1, backups(home));
                        }
                    });
                } catch (Exception error) { throw new IllegalStateException(error); }
            });
            assertTrue(gateEntered.await(5, TimeUnit.SECONDS));
            Future<?> invalidation = threads.submit(() -> {
                invalidationAttempted.countDown();
                synchronized (authority) { current.set(false); }
                invalidated.countDown();
            });
            assertTrue(invalidationAttempted.await(5, TimeUnit.SECONDS));
            assertFalse("Identity invalidation crossed a live commit transaction", invalidated.await(100, TimeUnit.MILLISECONDS));
            commitAllowed.countDown();
            publication.get(5, TimeUnit.SECONDS);
            invalidation.get(5, TimeUnit.SECONDS);
            assertFalse(current.get());
            assertTrue(ResourceArchive.ready(home));
            assertArrayEquals(newer.get("26.3/facts.json"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
            assertEquals(0, backups(home));
        } finally {
            commitAllowed.countDown();
            threads.shutdownNow();
            assertTrue(threads.awaitTermination(5, TimeUnit.SECONDS));
            stage.close();
        }
    }

    @Test public void identityRefusalAfterValidationDoesNotMoveThePredecessor() throws Exception {
        File home = temporary.newFolder("refused-identity-files");
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
        File staging = stage.directory();
        writePrepared(staging, replacement());
        AtomicInteger gates = new AtomicInteger();
        try {
            ResourceArchive.publishPrepared(stage, () -> {}, action -> {
                gates.incrementAndGet();
                assertEquals(0, backups(home));
                assertArrayEquals(text("{}"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
                throw new IOException("Original fixture identity invalidated before commit");
            });
            fail("A refused identity transaction published resources");
        } catch (IOException expected) { }
        assertEquals(1, gates.get());
        assertEquals(0, backups(home));
        assertTrue(ResourceArchive.ready(home));
        assertArrayEquals(text("{}"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
        assertFalse(staging.exists());
    }

    @Test public void cancellationAndChangedOwnerRestoreExactReadyPredecessor() throws Exception {
        for (int refusal : new int[] {1, 2}) {
            File home = temporary.newFolder();
            ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
            ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
            File staging = stage.directory();
            writePrepared(staging, replacement());
            AtomicInteger checks = new AtomicInteger();
            final int refuseAt = refusal;
            try {
                ResourceArchive.publishPrepared(stage, () -> {
                    if (checks.incrementAndGet() == refuseAt) {
                        if (refuseAt == 2) {
                            assertFalse(ResourceArchive.resources(home).exists());
                            assertEquals(1, backups(home));
                            throw new IOException("Selected original fixture owner changed");
                        }
                        throw new InterruptedIOException("Original fixture canceled");
                    }
                });
                fail("A refused publication completed");
            } catch (IOException expected) { }
            assertEquals(refusal, checks.get());
            assertTrue(ResourceArchive.ready(home));
            assertArrayEquals(text("{}"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
            assertEquals(0, backups(home));
            assertFalse(staging.exists());
        }
    }

    @Test public void privateExecutableAndDeepPreparedFilesCannotReplaceReadyResources() throws Exception {
        for (String unsafe : new String[] {"accounts.json", "native-data", "too-deep"}) {
            File home = temporary.newFolder();
            ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
            ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
            File staging = stage.directory();
            writePrepared(staging, replacement());
            if (unsafe.equals("too-deep")) {
                File nested = staging;
                for (int depth = 0; depth < 33; depth++) nested = new File(nested, "x");
                assertTrue(nested.mkdirs());
            } else {
                Files.write(new File(staging, unsafe).toPath(), unsafe.equals("native-data")
                    ? new byte[] {0x7f, 'E', 'L', 'F'} : text("private fixture marker"));
            }
            try { ResourceArchive.publishPrepared(stage, () -> {}); fail("Unsafe prepared content was published: " + unsafe); }
            catch (IOException expected) { }
            assertTrue(ResourceArchive.ready(home));
            assertArrayEquals(text("{}"), Files.readAllBytes(new File(ResourceArchive.resources(home), "facts.json").toPath()));
            assertEquals(0, backups(home));
        }
    }

    @Test public void linkedResourceStorageAndStageFilesAreRefusedWithoutTouchingTargets() throws Exception {
        File outside = temporary.newFolder("outside-private-storage");
        File marker = new File(outside, "marker.data");
        Files.write(marker.toPath(), text("outside fixture must survive"));
        File linkedHome = temporary.newFolder("linked-home");
        try { Files.createSymbolicLink(new File(linkedHome, "resources").toPath(), outside.toPath()); }
        catch (UnsupportedOperationException | IOException unavailable) {
            org.junit.Assume.assumeNoException("Host cannot create symbolic links", unavailable);
        }
        try { ResourceArchive.createPreparedStage(linkedHome); fail("A linked resource parent was adopted"); }
        catch (IOException expected) { }
        File home = temporary.newFolder("linked-content-home");
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(home);
        File staging = stage.directory();
        writePrepared(staging, fixture());
        File linked = new File(staging, "linked.data");
        Files.createSymbolicLink(linked.toPath(), marker.toPath());
        try { ResourceArchive.publishPrepared(stage, () -> {}); fail("A linked prepared file was published"); }
        catch (IOException expected) { }
        assertTrue(ResourceArchive.ready(home));
        assertArrayEquals(text("outside fixture must survive"), Files.readAllBytes(marker.toPath()));
        // Failed cleanup refuses a link rather than following or deleting its target.
        assertTrue(Files.isSymbolicLink(linked.toPath()));
        Files.delete(linked.toPath());
        stage.close();
    }

    @Test public void damagedReplacementPreservesExistingImportedResources() throws Exception {
        File home = temporary.newFolder("private-files");
        Map<String, byte[]> original = fixture();
        ResourceArchive.install(new ByteArrayInputStream(zipped(original)), home, (files, bytes) -> {});
        File facts = new File(ResourceArchive.resources(home), "facts.json");
        assertArrayEquals(text("{}"), Files.readAllBytes(facts.toPath()));
        assertTrue(ResourceArchive.ready(home));
        original.put("26.3/facts.json", text("changed content"));
        try {
            ResourceArchive.install(new ByteArrayInputStream(zipped(original)), home, (files, bytes) -> {});
            fail("A changed resource passed its recorded checksum");
        } catch (IOException expected) { }
        assertTrue(ResourceArchive.ready(home));
        assertArrayEquals(text("{}"), Files.readAllBytes(facts.toPath()));
    }

    @Test public void traversalPrivateDataAndAmbiguousZipPathsAreRefusedBeforePublication() throws Exception {
        for (String path : new String[] {"../outside.json", "/absolute.json", "26.3/accounts.json", "26.3/.secrets.json", "26.3/client.jar", "26.3/horizon-data.bin", "26.3/"}) {
            File stage = temporary.newFolder();
            Map<String, byte[]> files = new LinkedHashMap<>();
            files.put(path, text("private marker"));
            try {
                ResourceArchive.extract(new ByteArrayInputStream(zipped(files)), stage, (count, bytes) -> {});
                fail("An unsafe archive path was accepted: " + path);
            } catch (IOException expected) { }
            assertEquals(0, stage.list().length);
        }
        File stage = temporary.newFolder();
        Map<String, byte[]> duplicate = new LinkedHashMap<>();
        duplicate.put("assets/Foo.txt", text("first"));
        duplicate.put("assets/foo.txt", text("second"));
        try {
            ResourceArchive.extract(new ByteArrayInputStream(zipped(duplicate)), stage, (count, bytes) -> {});
            fail("Case-ambiguous resource paths were accepted");
        } catch (IOException expected) { }
        assertFalse(new File(temporary.getRoot(), "outside.json").exists());
    }

    @Test public void interruptedImportRestoresValidatedPredecessorAndPreservesWorlds() throws Exception {
        File home = temporary.newFolder("interrupted-files");
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        File worlds = new File(home, "game/saves/private-world");
        assertTrue(worlds.mkdirs());
        File saved = new File(worlds, "player-data.marker");
        Files.write(saved.toPath(), text("preserve this world"));
        File resources = new File(home, "resources");
        File predecessor = new File(resources, ".previous-11111111-1111-4111-8111-111111111111");
        Files.move(ResourceArchive.resources(home).toPath(), predecessor.toPath());
        File partial = new File(resources, ".import-22222222-2222-4222-8222-222222222222");
        assertTrue(partial.mkdir());
        Files.write(new File(partial, "partial.data").toPath(), text("unfinished"));
        ResourceArchive.PreparedStage active = ResourceArchive.createPreparedStage(home);
        File activeRoot = active.directory();
        File activeFile = new File(activeRoot, "still-preparing.data");
        Files.write(activeFile.toPath(), text("active original preparation"));
        ResourceArchive.recover(home);
        assertTrue(ResourceArchive.ready(home));
        assertFalse(predecessor.exists());
        assertFalse(partial.exists());
        assertTrue(activeRoot.isDirectory());
        assertArrayEquals(text("active original preparation"), Files.readAllBytes(activeFile.toPath()));
        active.close();
        assertArrayEquals(text("preserve this world"), Files.readAllBytes(saved.toPath()));
    }
}
