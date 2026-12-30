"""Real pipe/producer-boundary tests; no JDK compilation, Docker or downloads."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import queue
import threading
import unittest

from android.build_jre import BUILD_SLOT_ACK

SCRIPT = r'''
import json,sys
from pathlib import Path
sys.path.insert(0,sys.argv[1])
from build_jre import begin_target_build
record=Path(sys.argv[2]); marker=Path(sys.argv[3])
evidence={"configure_passed":True,"completed":False,"distribution_ready":False,
          "awaiting_build_slot":False,"target_make_started":False,"build_slot_acknowledged":False}
if begin_target_build(evidence,record,configure_only=sys.argv[4]=="configure-only",wait_for_slot=sys.argv[4]!="default"):
    marker.write_text("original make-boundary fixture, not a target compiler")
'''


class AndroidJreSlot(unittest.TestCase):
    def producer(self, directory, mode="gated"):
        root = Path(directory)
        process = subprocess.Popen([sys.executable,"-u","-c",SCRIPT,
                                    str(Path(__file__).parent.resolve()/"android"),
                                    str(root/"evidence.json"),str(root/"make-boundary.txt"),mode],
                                   stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        self.addCleanup(self.reap,process)
        return process,root/"evidence.json",root/"make-boundary.txt"

    @staticmethod
    def reap(process):
        if process.poll() is None:
            process.kill()
        process.communicate(timeout=5)

    def wait_for_gate(self, process, record):
        lines=queue.Queue(maxsize=1)
        threading.Thread(target=lambda:lines.put(process.stdout.readline(1024)),daemon=True).start()
        line=lines.get(timeout=5)
        self.assertEqual(json.loads(line),{"awaiting_build_slot":True,"target_make_started":False})
        self.assertIsNone(process.poll(),"Producer ended before its gate")
        # The status is emitted only after the atomic record write. The producer
        # is blocked on stdin here, so Windows readers cannot race a replacement.
        evidence=json.loads(record.read_text())
        self.assertTrue(evidence["awaiting_build_slot"])
        return evidence

    def test_target_boundary_blocks_until_one_exact_acknowledgement(self):
        with tempfile.TemporaryDirectory() as directory:
            process,record,marker=self.producer(directory)
            evidence=self.wait_for_gate(process,record)
            self.assertFalse(evidence["target_make_started"])
            self.assertFalse(evidence["completed"])
            self.assertFalse(marker.exists())
            process.communicate(BUILD_SLOT_ACK+"\n",timeout=5)
            self.assertEqual(process.returncode,0)
            evidence=json.loads(record.read_text())
            self.assertFalse(evidence["awaiting_build_slot"])
            self.assertTrue(evidence["build_slot_acknowledged"])
            self.assertTrue(evidence["target_make_started"])
            self.assertTrue(marker.is_file())

    def test_eof_and_unexpected_input_never_cross_the_target_boundary(self):
        for value in ("","wrong\n",BUILD_SLOT_ACK+" \n"," "+BUILD_SLOT_ACK+"\n"):
            with self.subTest(value=value), tempfile.TemporaryDirectory() as directory:
                process,record,marker=self.producer(directory)
                self.wait_for_gate(process,record)
                process.communicate(value,timeout=5)
                self.assertNotEqual(process.returncode,0)
                evidence=json.loads(record.read_text())
                self.assertFalse(evidence["awaiting_build_slot"])
                self.assertFalse(evidence["build_slot_acknowledged"])
                self.assertFalse(evidence["target_make_started"])
                self.assertFalse(marker.exists())

    def test_configure_only_stays_incomplete_and_default_needs_no_ack(self):
        for mode,started in (("configure-only",False),("default",True)):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as directory:
                process,record,marker=self.producer(directory,mode)
                process.communicate("",timeout=5)
                self.assertEqual(process.returncode,0)
                evidence=json.loads(record.read_text())
                self.assertFalse(evidence["awaiting_build_slot"])
                self.assertFalse(evidence["completed"])
                self.assertFalse(evidence["distribution_ready"])
                self.assertEqual(evidence["target_make_started"],started)
                self.assertEqual(marker.exists(),started)


if __name__=="__main__":
    unittest.main()
