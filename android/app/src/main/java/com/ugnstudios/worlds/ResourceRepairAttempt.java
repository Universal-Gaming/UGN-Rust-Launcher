package com.ugnstudios.worlds;

/** Limit background repair to one attempt per activity; explicit Verify retries. */
final class ResourceRepairAttempt {
    private boolean attempted;

    boolean shouldRestore(boolean ready, boolean hasApprovedSource) {
        if (ready || !hasApprovedSource || attempted) return false;
        attempted = true;
        return true;
    }

    void manualImport() { attempted = true; }
    void retry() { attempted = false; }
}
