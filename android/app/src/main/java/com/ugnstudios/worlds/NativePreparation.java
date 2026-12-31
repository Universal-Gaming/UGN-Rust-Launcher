package com.ugnstudios.worlds;

import android.content.Context;
import java.io.InterruptedIOException;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.BooleanSupplier;

/** Private JNI backend. The native dispatch verifies runtime and the selected owner itself. */
final class NativePreparation implements AndroidPreparation.Backend {
    private final Context context;
    NativePreparation(Context context) { this.context = context.getApplicationContext(); }

    @Override public AndroidPreparation.Handle open(long operation) throws AndroidPreparation.RuntimeUnavailable {
        final long id;
        try { id = nativeCreate(); }
        catch (LinkageError missingEntry) { throw new AndroidPreparation.RuntimeUnavailable(); }
        if (id <= 0) throw new AndroidPreparation.RuntimeUnavailable();
        return new Handle(id);
    }

    private final class Handle implements AndroidPreparation.Handle {
        private final AtomicLong id;
        private final AtomicBoolean invoked = new AtomicBoolean();
        Handle(long value) { id = new AtomicLong(value); }

        @Override public AndroidPreparation.Result prepare(byte[] session, AndroidPreparationGrant grant,
                BooleanSupplier active, AndroidPreparation.Progress progress) throws Exception {
            long owned = id.get();
            if (owned <= 0 || !invoked.compareAndSet(false, true)) throw new IllegalStateException("Preparation handle consumed");
            if (!active.getAsBoolean()) return AndroidPreparation.Result.CANCELED;
            try (ResourceArchive.PreparedStage stage = ResourceArchive.createPreparedStage(context.getFilesDir())) {
                final int status;
                try { status = nativePrepare(owned, session, context, stage.directory().getAbsolutePath(), active,
                    (phase, done, total) -> {
                        AndroidPreparation.Phase[] phases = AndroidPreparation.Phase.values();
                        if (phase >= 0 && phase < phases.length && active.getAsBoolean()) progress.update(phases[phase], done, total);
                    }); }
                catch (LinkageError missingEntry) { return AndroidPreparation.Result.RUNTIME_UNAVAILABLE; }
                switch (status) {
                    case 1: return AndroidPreparation.Result.CANCELED;
                    case 2: return AndroidPreparation.Result.OWNER_REQUIRED;
                    case 3: return AndroidPreparation.Result.RUNTIME_UNAVAILABLE;
                    case 5: return AndroidPreparation.Result.NETWORK_UNAVAILABLE;
                    case 6: return AndroidPreparation.Result.NO_SPACE;
                    case 0: break;
                    default: return AndroidPreparation.Result.FAILED;
                }
                if (!active.getAsBoolean()) return AndroidPreparation.Result.CANCELED;
                progress.update(AndroidPreparation.Phase.PUBLISHING, 0, 1);
                ResourceArchive.publishPrepared(stage,
                    () -> { if (!active.getAsBoolean()) throw new InterruptedIOException("Preparation canceled"); },
                    commit -> grant.publish(commit::run));
                return AndroidPreparation.Result.READY;
            }
        }

        @Override public void cancel() {
            long owned = id.get();
            if (owned > 0) nativeCancel(owned); // Stale IDs are never recycled to another job.
        }

        @Override public void close() {
            long owned = id.get();
            if (owned <= 0) return;
            if (!nativeClose(owned)) throw new IllegalStateException("Owned preparation cleanup is incomplete");
            id.compareAndSet(owned, 0);
        }
    }

    interface Progress { void update(int phase, long done, long total); }
    private static native long nativeCreate();
    private static native boolean nativeCancel(long handle);
    private static native boolean nativeClose(long handle);
    private static native int nativePrepare(long handle, byte[] transientSession, Context context,
        String ownedStageDirectory, BooleanSupplier currentOwner, Progress progress);
}
