package com.ugnstudios.worlds;

import org.junit.Test;
import static org.junit.Assert.*;

public class ResourceRepairAttemptTest {
    @Test public void onlyRepairsMissingFilesWithAnApprovedSource() {
        ResourceRepairAttempt attempt = new ResourceRepairAttempt();
        assertFalse(attempt.shouldRestore(true, true));
        assertFalse(attempt.shouldRestore(false, false));
        assertTrue(attempt.shouldRestore(false, true));
        assertFalse(attempt.shouldRestore(false, true));
    }

    @Test public void manualRetryRestoresOnceWithoutALoop() {
        ResourceRepairAttempt attempt = new ResourceRepairAttempt();
        attempt.manualImport();
        assertFalse(attempt.shouldRestore(false, true));
        attempt.retry();
        assertTrue(attempt.shouldRestore(false, true));
        assertFalse(attempt.shouldRestore(false, true));
    }
}
