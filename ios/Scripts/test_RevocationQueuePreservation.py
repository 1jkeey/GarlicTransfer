"""Source regression guard for the iOS-only revocation checkpoint boundary."""
import unittest
from pathlib import Path

SOURCE = (Path(__file__).resolve().parents[1] / "App" / "GarlicTransferApp.swift").read_text()

class RevocationQueuePreservationTests(unittest.TestCase):
    def test_revocation_checkpoint_does_not_rewrite_jobs(self):
        body = SOURCE.split("private func checkpointRevokedJobsIfIdle()->Bool {", 1)[1].split("    var savedRevokedInputs:", 1)[0]
        self.assertIn("try flushAcceptedJobCheckpoint()", body)
        for mutation in ("items=", "items.remove", ".job=nil", ".phase=", ".remoteBatchID=nil", ".remoteEncryptImage=nil", "acceptanceNeedsCheckpoint=false"):
            self.assertNotIn(mutation, body)
        verification_guard = "if !accountStatusRejected && (garlicSavesAccount != nil || hostedKeyVerified)"
        self.assertIn(verification_guard, body)
        self.assertLess(body.index("try flushAcceptedJobCheckpoint()"), body.index(verification_guard))
        self.assertLess(body.index(verification_guard), body.index("revocationCleanupPending=false"))
        self.assertEqual(body.count("revocationCleanupPending=false"), 1)

    def test_custom_key_verification_and_replacement_preserve_rejection(self):
        refresh = SOURCE.split("    func refreshAccountStatus(", 1)[1].split("    private var remoteWorkAllowed", 1)[0]
        success = refresh.split("let account=try await client.hostedAccountStatus(key:key)", 1)[1].split("} catch {", 1)[0]
        self.assertIn("self.accountRefreshID==id,self.workerOrigin==origin,self.credentials?.worker_key==key", success)
        self.assertIn("self.hostedKeyVerified=account==nil && origin != OnlineNetworkSettings.defaultOrigin", success)
        self.assertLess(success.index("self.accountStatusRejected=false"), success.index("self.checkpointRevokedJobsIfIdle()"))
        failure = refresh.split("} catch {", 1)[1]
        self.assertIn("self.hostedKeyVerified=false", failure)
        self.assertNotIn("self.accountStatusRejected=false", failure)

        replacement = SOURCE.split("    func setManualWorkerKey(", 1)[1].split("    func setOnlineProxy(", 1)[0]
        self.assertIn("guard canEditManualWorkerKey", replacement)
        self.assertLess(replacement.index("client.hostedAccountStatus(key:key)"), replacement.index("try Keychain.save(value,origin:workerOrigin)"))
        self.assertIn("credentials?.installation_id==previous?.installation_id", replacement)
        self.assertLess(replacement.index("try flushAcceptedJobCheckpoint()"), replacement.index("try Keychain.save(value,origin:workerOrigin)"))
        self.assertIn("invalidateAccountStatus(preserveRejection:revocationCleanupPending)", replacement)
        self.assertNotIn("revocationCleanupPending=false", replacement)
        self.assertNotIn('removeObject(forKey:"garlicRevocationCleanupPending")', replacement)

    def test_rejection_survives_restart_and_approval_is_not_blocked(self):
        self.assertIn('var accountStatusRejected=UserDefaults.standard.bool(forKey:"garlicRevocationCleanupPending")', SOURCE)
        body = SOURCE.split("    func authorize() {", 1)[1].split("    func reportImportEvent", 1)[0]
        self.assertIn("guard checkpointRevokedJobsIfIdle()", body)
        self.assertNotIn("guard !revocationCleanupPending", body)
        self.assertLess(body.index("try persist()"), body.index("try Keychain.save(replacement"))
        self.assertLess(body.index("try Keychain.save(replacement"), body.index('removeObject(forKey:"garlicRevocationCleanupPending")'))
