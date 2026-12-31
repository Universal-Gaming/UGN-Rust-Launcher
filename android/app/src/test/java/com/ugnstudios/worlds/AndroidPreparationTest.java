package com.ugnstudios.worlds;

import static org.junit.Assert.*;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import java.nio.channels.FileChannel;
import java.util.ArrayList;
import java.util.List;
import java.util.Queue;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.BooleanSupplier;

/** Controller-only original file fixtures; no JNI/runtime, network or account data. */
public final class AndroidPreparationTest {
    @Rule public final TemporaryFolder temporary = new TemporaryFolder();

    private static byte[] text(String value) { return value.getBytes(StandardCharsets.UTF_8); }

    private static AndroidPreparationGrant grant(byte[] original, AtomicBoolean current, Object accountLock) throws Exception {
        return new AndroidPreparationGrant(original, current::get, action -> {
            synchronized (accountLock) {
                if (!current.get()) throw new IOException("Original fixture owner changed");
                action.run();
            }
        });
    }

    private static void wiped(byte[] bytes) { for (byte value : bytes) assertEquals(0, value); }
    private static void await(CountDownLatch latch) throws Exception { assertTrue(latch.await(5, TimeUnit.SECONDS)); }

    private static final class Events implements AndroidPreparation.Listener {
        final List<AndroidPreparation.Result> results = new ArrayList<>();
        int progresses;
        @Override public void progress(AndroidPreparation.Phase phase, long done, long total) { progresses++; }
        @Override public void finished(AndroidPreparation.Result result) { results.add(result); }
    }

    private static final class FileHandle implements AndroidPreparation.Handle {
        final Path stage, published;
        final String content;
        final CountDownLatch started = new CountDownLatch(1);
        final CountDownLatch proceed = new CountDownLatch(1);
        final AtomicBoolean canceled = new AtomicBoolean();
        boolean closed;
        FileHandle(Path root, String content) { this.stage = root.resolve(content + ".stage"); this.published = root.resolve("published.txt"); this.content = content; }
        @Override public AndroidPreparation.Result prepare(byte[] session, AndroidPreparationGrant grant,
                BooleanSupplier active, AndroidPreparation.Progress progress) throws Exception {
            assertEquals("original synthetic session " + content, new String(session, StandardCharsets.UTF_8));
            Files.write(stage, text(content));
            progress.update(AndroidPreparation.Phase.PREPARING, 1, 2);
            started.countDown();
            assertTrue("Original file fixture was not released", proceed.await(5, TimeUnit.SECONDS));
            if (canceled.get() || !active.getAsBoolean()) return AndroidPreparation.Result.CANCELED;
            grant.publish(() -> {
                if (!active.getAsBoolean()) throw new IOException("Original fixture canceled");
                Files.move(stage, published, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            });
            return AndroidPreparation.Result.READY;
        }
        @Override public void cancel() { canceled.set(true); proceed.countDown(); }
        @Override public void close() {
            try { Files.deleteIfExists(stage); }
            catch (IOException error) { throw new IllegalStateException(error); }
            closed = true;
        }
    }

    @Test public void canceledOldOperationCannotPublishOrUpdateItsReplacement() throws Exception {
        Path root = temporary.newFolder().toPath();
        Object accountLock = new Object();
        AtomicBoolean current = new AtomicBoolean(true);
        FileHandle first = new FileHandle(root, "first"), second = new FileHandle(root, "second");
        ExecutorService worker = Executors.newSingleThreadExecutor();
        Queue<Runnable> callbacks = new ConcurrentLinkedQueue<>();
        Events events = new Events();
        byte[] firstBytes = text("original synthetic session first"), secondBytes = text("original synthetic session second");
        AndroidPreparation controller = new AndroidPreparation(worker, callbacks::add,
            id -> id == 1 ? first : second, events);
        try {
            assertTrue(controller.start(grant(firstBytes, current, accountLock)));
            await(first.started);
            controller.cancel();
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            assertFalse(controller.isBusy());
            assertTrue(first.closed);
            assertFalse(Files.exists(root.resolve("published.txt")));
            wiped(firstBytes);
            assertTrue(controller.start(grant(secondBytes, current, accountLock)));
            await(second.started);
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertEquals(1, events.progresses); // Only the live replacement's progress is delivered.
            assertTrue(events.results.isEmpty());
            second.proceed.countDown();
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertEquals("second", Files.readString(root.resolve("published.txt")));
            assertEquals(List.of(AndroidPreparation.Result.READY), events.results);
            assertEquals(1, events.progresses);
            assertFalse(second.canceled.get());
            assertTrue(second.closed);
            wiped(secondBytes);
        } finally { controller.close(); first.cancel(); second.cancel(); worker.shutdownNow(); assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS)); }
    }

    @Test public void ownerChangeKeepsTheExactPredecessorAndClearsTransientSession() throws Exception {
        Path root = temporary.newFolder().toPath();
        Files.write(root.resolve("published.txt"), text("retained original predecessor"));
        Object accountLock = new Object();
        AtomicBoolean current = new AtomicBoolean(true);
        FileHandle handle = new FileHandle(root, "changed-owner");
        ExecutorService worker = Executors.newSingleThreadExecutor();
        Queue<Runnable> callbacks = new ConcurrentLinkedQueue<>();
        Events events = new Events();
        byte[] bytes = text("original synthetic session changed-owner");
        AndroidPreparation controller = new AndroidPreparation(worker, callbacks::add, id -> handle, events);
        try {
            assertTrue(controller.start(grant(bytes, current, accountLock)));
            await(handle.started);
            synchronized (accountLock) { current.set(false); }
            handle.proceed.countDown();
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertEquals("retained original predecessor", Files.readString(root.resolve("published.txt")));
            assertFalse(Files.exists(handle.stage));
            assertEquals(List.of(AndroidPreparation.Result.CANCELED), events.results);
            assertTrue(handle.closed);
            wiped(bytes);
        } finally { controller.close(); handle.cancel(); worker.shutdownNow(); assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS)); }
    }

    @Test public void closeBeforeWorkerStartNeverOpensBackendAndWipesUnconsumedGrant() throws Exception {
        Queue<Runnable> work = new ConcurrentLinkedQueue<>(), callbacks = new ConcurrentLinkedQueue<>();
        AtomicBoolean current = new AtomicBoolean(true);
        Events events = new Events();
        byte[] bytes = text("original synthetic queued session");
        AndroidPreparation controller = new AndroidPreparation(work::add, callbacks::add,
            id -> { throw new AssertionError("Closed operation opened a backend"); }, events);
        assertTrue(controller.start(grant(bytes, current, new Object())));
        controller.close();
        work.remove().run();
        for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
        assertFalse(controller.isBusy());
        assertTrue(events.results.isEmpty());
        wiped(bytes);
    }

    @Test public void cancellationAfterWorkerCompletionInvalidatesItsQueuedReady() throws Exception {
        Path root = temporary.newFolder().toPath();
        FileHandle handle = new FileHandle(root, "finished");
        handle.proceed.countDown();
        ExecutorService worker = Executors.newSingleThreadExecutor();
        Queue<Runnable> callbacks = new ConcurrentLinkedQueue<>();
        Events events = new Events();
        byte[] bytes = text("original synthetic session finished");
        AndroidPreparation controller = new AndroidPreparation(worker, callbacks::add, id -> handle, events);
        try {
            assertTrue(controller.start(grant(bytes, new AtomicBoolean(true), new Object())));
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            assertEquals("finished", Files.readString(root.resolve("published.txt")));
            assertFalse(controller.isBusy());
            controller.cancel(); // Background/account change can occur after the worker returns.
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertTrue("A canceled completion advertised stale readiness", events.results.isEmpty());
            wiped(bytes);
        } finally { controller.close(); worker.shutdownNow(); assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS)); }
    }

    @Test public void unavailableRuntimeReportsRefusalAndWipesTheUnusedSession() throws Exception {
        ExecutorService worker = Executors.newSingleThreadExecutor();
        Queue<Runnable> callbacks = new ConcurrentLinkedQueue<>();
        Events events = new Events();
        byte[] bytes = text("original unavailable-runtime session");
        AndroidPreparation controller = new AndroidPreparation(worker, callbacks::add,
            id -> { throw new AndroidPreparation.RuntimeUnavailable(); }, events);
        try {
            assertTrue(controller.start(grant(bytes, new AtomicBoolean(true), new Object())));
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertFalse(controller.isBusy());
            assertEquals(List.of(AndroidPreparation.Result.RUNTIME_UNAVAILABLE), events.results);
            wiped(bytes);
        } finally { controller.close(); worker.shutdownNow(); assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS)); }
    }

    @Test public void failedHandleCloseLatchesUnusableAndRetainsOnlyItsOwnedCleanup() throws Exception {
        Path root = temporary.newFolder().toPath();
        FileChannel owned = FileChannel.open(root.resolve("owned-native-resource.fixture"),
            StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE);
        AtomicBoolean failClose = new AtomicBoolean(true);
        ExecutorService worker = Executors.newSingleThreadExecutor();
        Queue<Runnable> callbacks = new ConcurrentLinkedQueue<>();
        Events events = new Events();
        AndroidPreparation.Handle handle = new AndroidPreparation.Handle() {
            @Override public AndroidPreparation.Result prepare(byte[] payload, AndroidPreparationGrant grant,
                    BooleanSupplier active, AndroidPreparation.Progress progress) throws Exception {
                owned.write(java.nio.ByteBuffer.wrap(text("original scoped resource")));
                return AndroidPreparation.Result.READY;
            }
            @Override public void cancel() { throw new IllegalStateException("Original cancel failure fixture"); }
            @Override public void close() {
                if (failClose.get()) throw new IllegalStateException("Original cleanup failure fixture");
                try { owned.close(); }
                catch (IOException error) { throw new IllegalStateException(error); }
            }
        };
        AndroidPreparation controller = new AndroidPreparation(worker, callbacks::add, id -> handle, events);
        byte[] first = text("original failure session"), rejected = text("replacement must be refused");
        try {
            assertTrue(controller.start(grant(first, new AtomicBoolean(true), new Object())));
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertEquals(List.of(AndroidPreparation.Result.FAILED), events.results);
            assertTrue(controller.isBusy());
            assertTrue("Fixture cleanup unexpectedly released the resource", owned.isOpen());
            assertFalse(controller.start(grant(rejected, new AtomicBoolean(true), new Object())));
            wiped(first); wiped(rejected);
            controller.cancel(); // A broken cancel callback must not escape to the UI.
            failClose.set(false);
            controller.close();
            worker.submit(() -> {}).get(5, TimeUnit.SECONDS);
            assertFalse("The retained owned handle was not retried", owned.isOpen());
            assertFalse(controller.isBusy());
            assertFalse(controller.start(grant(text("still unavailable"), new AtomicBoolean(true), new Object())));
        } finally {
            failClose.set(false); controller.close(); owned.close(); worker.shutdownNow();
            assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS));
        }
    }

    @Test public void serialCancellationDrainWaitsForActualOwnedCleanupBeforeUnlocking() throws Exception {
        Path root = temporary.newFolder().toPath();
        FileChannel owned = FileChannel.open(root.resolve("owned-cleanup.fixture"),
            StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE);
        CountDownLatch closing = new CountDownLatch(1), release = new CountDownLatch(1), drained = new CountDownLatch(1);
        AtomicBoolean canceled = new AtomicBoolean();
        ExecutorService worker = Executors.newSingleThreadExecutor();
        Queue<Runnable> callbacks = new ConcurrentLinkedQueue<>();
        Events events = new Events();
        AndroidPreparation.Handle handle = new AndroidPreparation.Handle() {
            @Override public AndroidPreparation.Result prepare(byte[] payload, AndroidPreparationGrant grant,
                    BooleanSupplier active, AndroidPreparation.Progress progress) throws Exception {
                owned.write(java.nio.ByteBuffer.wrap(text("original cleanup fixture")));
                return AndroidPreparation.Result.READY;
            }
            @Override public void cancel() { canceled.set(true); }
            @Override public void close() {
                closing.countDown();
                try {
                    if (!release.await(5, TimeUnit.SECONDS)) throw new IllegalStateException("Fixture cleanup was not released");
                    owned.close();
                } catch (Exception refused) { throw new IllegalStateException(refused); }
            }
        };
        AndroidPreparation controller = new AndroidPreparation(worker, callbacks::add, id -> handle, events);
        byte[] payload = text("original scoped session fixture");
        try {
            assertTrue(controller.start(grant(payload, new AtomicBoolean(true), new Object())));
            await(closing);
            controller.cancel();
            java.util.concurrent.Future<Boolean> afterCleanup = worker.submit(() -> {
                drained.countDown();
                return controller.isBusy();
            });
            assertTrue(canceled.get());
            assertTrue(controller.isBusy());
            assertTrue(owned.isOpen());
            assertEquals("Serial drain ran before its preceding cleanup", 1, drained.getCount());
            release.countDown();
            assertFalse(afterCleanup.get(5, TimeUnit.SECONDS));
            assertFalse(owned.isOpen());
            wiped(payload);
            for (Runnable callback; (callback = callbacks.poll()) != null;) callback.run();
            assertFalse(events.results.contains(AndroidPreparation.Result.READY));
        } finally {
            release.countDown(); controller.close(); worker.shutdown();
            assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS)); owned.close();
        }
    }

    @Test public void closingDuringActiveCleanupKeepsItsLateFailureRetryAheadOfShutdown() throws Exception {
        Path root = temporary.newFolder().toPath();
        FileChannel owned = FileChannel.open(root.resolve("late-cleanup.fixture"),
            StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE);
        CountDownLatch firstClose = new CountDownLatch(1), release = new CountDownLatch(1);
        java.util.concurrent.atomic.AtomicInteger closes = new java.util.concurrent.atomic.AtomicInteger();
        ExecutorService worker = Executors.newSingleThreadExecutor();
        AndroidPreparation.Handle handle = new AndroidPreparation.Handle() {
            @Override public AndroidPreparation.Result prepare(byte[] payload, AndroidPreparationGrant grant,
                    BooleanSupplier active, AndroidPreparation.Progress progress) throws Exception {
                owned.write(java.nio.ByteBuffer.wrap(text("original retained cleanup fixture")));
                return AndroidPreparation.Result.READY;
            }
            @Override public void cancel() { }
            @Override public void close() {
                if (closes.incrementAndGet() == 1) {
                    firstClose.countDown();
                    try {
                        if (!release.await(5, TimeUnit.SECONDS)) throw new IllegalStateException("Fixture not released");
                    } catch (InterruptedException error) { Thread.currentThread().interrupt(); }
                    throw new IllegalStateException("Original first cleanup failure fixture");
                }
                try { owned.close(); }
                catch (IOException refused) { throw new IllegalStateException(refused); }
            }
        };
        AndroidPreparation controller = new AndroidPreparation(worker, callback -> { }, id -> handle, new Events());
        byte[] payload = text("original late-close session fixture");
        try {
            assertTrue(controller.start(grant(payload, new AtomicBoolean(true), new Object())));
            await(firstClose);
            controller.close(); // It is not yet known that this live close will fail.
            worker.execute(() -> {
                try { controller.close(); }
                finally { worker.shutdown(); }
            });
            release.countDown();
            assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS));
            assertEquals(2, closes.get());
            assertFalse(owned.isOpen());
            assertFalse(controller.isBusy());
            wiped(payload);
        } finally {
            release.countDown(); controller.close(); worker.shutdown();
            assertTrue(worker.awaitTermination(5, TimeUnit.SECONDS)); owned.close();
        }
    }
}
