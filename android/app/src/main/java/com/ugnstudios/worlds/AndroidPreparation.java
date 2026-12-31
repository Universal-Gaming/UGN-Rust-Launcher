package com.ugnstudios.worlds;

import java.util.Arrays;
import java.util.concurrent.Executor;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.BooleanSupplier;

/** Nonexported operation controller; it has no Intent, credential file or download URL API. */
final class AndroidPreparation implements AutoCloseable {
    enum Phase { VERIFYING_OWNER, DOWNLOADING_INPUTS, PREPARING, VERIFYING_FILES, PUBLISHING }
    enum Result { READY, CANCELED, OWNER_REQUIRED, RUNTIME_UNAVAILABLE, FAILED, NETWORK_UNAVAILABLE, NO_SPACE }
    static final class RuntimeUnavailable extends Exception { private static final long serialVersionUID = 1L; }
    interface Progress { void update(Phase phase, long done, long total); }
    interface Listener { void progress(Phase phase, long done, long total); void finished(Result result); }
    interface Backend { Handle open(long operation) throws Exception; }
    interface Handle extends AutoCloseable {
        Result prepare(byte[] session, AndroidPreparationGrant grant, BooleanSupplier active, Progress progress) throws Exception;
        /** Nonblocking: set only this operation's cancellation request. */
        void cancel();
        /** Return only after this handle's child/threads have stopped. */
        @Override void close();
    }

    private static final class Operation {
        final long id;
        final AndroidPreparationGrant grant;
        final AtomicBoolean canceled = new AtomicBoolean();
        volatile Handle handle;
        Operation(long id, AndroidPreparationGrant grant) { this.id = id; this.grant = grant; }
        boolean current() { return !canceled.get() && grant.isCurrent(); }
    }

    private final Executor worker;
    private final Executor callbacks;
    private final Backend backend;
    private final Listener listener;
    private long latest;
    private long callbackGeneration;
    private boolean closed;
    private boolean unusable;
    private Operation active;

    AndroidPreparation(Executor worker, Executor callbacks, Backend backend, Listener listener) {
        if (worker == null || callbacks == null || backend == null || listener == null) throw new IllegalArgumentException();
        this.worker = worker; this.callbacks = callbacks; this.backend = backend; this.listener = listener;
    }

    /** Always consumes the supplied grant, including when another operation is busy. */
    boolean start(AndroidPreparationGrant grant) {
        if (grant == null) return false;
        if (!grant.isCurrent()) { grant.close(); return false; }
        final Operation operation;
        synchronized (this) {
            if (closed || unusable || active != null || latest == Long.MAX_VALUE || callbackGeneration == Long.MAX_VALUE) {
                grant.close(); return false;
            }
            callbackGeneration++;
            operation = new Operation(++latest, grant);
            active = operation;
        }
        try { worker.execute(() -> run(operation)); }
        catch (RuntimeException rejected) { operation.grant.close(); finish(operation, Result.FAILED); }
        return true;
    }

    synchronized boolean isBusy() { return active != null; }

    void cancel() {
        final Operation operation;
        synchronized (this) {
            // Also invalidates a completion already queued after its worker exited.
            if (callbackGeneration == Long.MAX_VALUE) unusable = true;
            else callbackGeneration++;
            operation = active;
            if (operation != null) operation.canceled.set(true);
        }
        cancelHandle(operation);
    }

    private static void cancelHandle(Operation operation) {
        if (operation != null && operation.handle != null) {
            try { operation.handle.cancel(); }
            catch (RuntimeException | LinkageError refused) { /* close still owns and must reap this handle. */ }
        }
    }

    private void run(Operation operation) {
        Result result = Result.FAILED;
        boolean cleanupFailed = false;
        byte[] session = null;
        Handle handle = null;
        try {
            if (!operation.current()) { result = Result.CANCELED; return; }
            handle = backend.open(operation.id);
            if (handle == null) throw new IllegalStateException("Preparation backend unavailable");
            operation.handle = handle;
            if (!operation.current()) { handle.cancel(); result = Result.CANCELED; return; }
            session = operation.grant.takePayload();
            result = handle.prepare(session, operation.grant, operation::current,
                (phase, done, total) -> progress(operation, phase, done, total));
            if (result == null) result = Result.FAILED;
        } catch (RuntimeUnavailable missingRuntime) {
            result = operation.current() ? Result.RUNTIME_UNAVAILABLE : Result.CANCELED;
        } catch (Exception refused) {
            result = operation.current() ? Result.FAILED : Result.CANCELED;
        } finally {
            if (session != null) Arrays.fill(session, (byte) 0);
            if (handle != null) {
                try { handle.close(); }
                catch (RuntimeException | LinkageError failedCleanup) { cleanupFailed = true; }
            }
            if (!operation.current()) result = Result.CANCELED;
            if (cleanupFailed) {
                synchronized (this) { unusable = true; }
                operation.canceled.set(true);
                cancelHandle(operation);
                result = Result.FAILED;
            } else operation.handle = null;
            operation.grant.close();
            finish(operation, result, !cleanupFailed);
        }
    }

    private void progress(Operation operation, Phase phase, long done, long total) {
        if (phase == null || done < 0 || total < done || !operation.current()) return;
        post(() -> {
            synchronized (this) {
                if (closed || active != operation || !operation.current()) return;
                listener.progress(phase, done, total);
            }
        });
    }

    private void finish(Operation operation, Result result) {
        finish(operation, result, true);
    }

    private void finish(Operation operation, Result result, boolean released) {
        final long generation;
        synchronized (this) {
            if (released && active == operation) active = null;
            generation = callbackGeneration;
        }
        post(() -> {
            synchronized (this) {
                if (!closed && (released || active == operation)
                    && latest == operation.id && callbackGeneration == generation) listener.finished(result);
            }
        });
    }

    private void post(Runnable callback) {
        try { callbacks.execute(callback); }
        catch (RuntimeException closedDispatcher) { /* All owned resources are already scoped to the worker. */ }
    }

    @Override public void close() {
        final Operation retained;
        synchronized (this) { closed = true; retained = unusable ? active : null; }
        cancel();
        if (retained != null) {
            try { worker.execute(() -> {
                Handle handle = retained.handle;
                if (handle == null) return;
                try {
                    handle.close();
                    retained.handle = null;
                    synchronized (this) { if (active == retained) active = null; }
                } catch (RuntimeException | LinkageError refused) { /* Keep this exact handle for a scoped retry. */ }
            }); } catch (RuntimeException closedWorker) { /* Retained handle remains owned and unusable. */ }
        }
    }
}
