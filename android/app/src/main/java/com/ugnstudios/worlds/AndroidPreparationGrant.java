package com.ugnstudios.worlds;

import java.io.IOException;
import java.util.Arrays;
import java.util.function.BooleanSupplier;

/** One operation's transient session; the native verifier must independently check ownership. */
final class AndroidPreparationGrant implements AutoCloseable {
    interface Action { void run() throws IOException; }
    interface Publisher { void publish(Action action) throws IOException; }

    private byte[] payload;
    private volatile boolean closed;
    private final BooleanSupplier current;
    private final Publisher publisher;

    AndroidPreparationGrant(byte[] payload, BooleanSupplier current, Publisher publisher) throws IOException {
        if (payload == null || payload.length == 0 || payload.length > 24 * 1024
            || current == null || publisher == null) throw new IOException("Preparation session unavailable");
        this.payload = payload;
        this.current = current;
        this.publisher = publisher;
    }

    boolean isCurrent() {
        if (closed) return false;
        try { return current.getAsBoolean() && !closed; }
        catch (RuntimeException refused) { return false; }
    }

    /** Transfers the sole buffer to its caller, which must wipe it in a finally block. */
    byte[] takePayload() throws IOException {
        if (!isCurrent()) throw new IOException("Preparation session changed");
        synchronized (this) {
            if (closed || payload == null) throw new IOException("Preparation session already consumed");
            byte[] taken = payload;
            payload = null;
            return taken;
        }
    }

    /** Only the final rename/rollback commit belongs here; validate/hash/clean up outside it. */
    void publish(Action action) throws IOException {
        if (!isCurrent() || action == null) throw new IOException("Preparation session changed");
        publisher.publish(() -> {
            if (!isCurrent()) throw new IOException("Preparation session changed");
            action.run();
        });
    }

    @Override public synchronized void close() {
        closed = true;
        if (payload != null) Arrays.fill(payload, (byte) 0);
        payload = null;
    }
}
