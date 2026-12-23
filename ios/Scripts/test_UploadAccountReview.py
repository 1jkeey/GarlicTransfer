"""Source guards for the read-only account check and metadata-only review."""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MODEL = (ROOT / "App/GarlicTransferApp.swift").read_text()
REVIEW = (ROOT / "App/RegionView.swift").read_text()
LIBRARY = (ROOT / "App/UploadLibrary.swift").read_text()

class UploadAccountReviewTests(unittest.TestCase):
    def test_review_requires_current_account_check(self):
        self.assertIn("selectionInspected && accountInspectionComplete && readinessReasons.isEmpty", REVIEW)
        self.assertIn("accountInspectionComplete,let accountCheckError", REVIEW)
        self.assertIn(".task(id:accountInspectionKey)", REVIEW)
        self.assertIn("metadataRefresh=UUID()", REVIEW)
        self.assertIn("key==accountInspectionKey", REVIEW)
        self.assertIn('privacyMode ? model.localized("Account ID hidden") : account', REVIEW)
        self.assertIn("if !privacyMode {Text(name)", REVIEW)

    def test_refresh_does_not_offer_download_selection(self):
        self.assertIn("metadataOnly:true", REVIEW)
        self.assertIn('if !metadataOnly && model.downloadPhase == "select"', MODEL)
        self.assertIn("if !metadataOnly && experimentalLayout && model.downloading", MODEL)

    def test_preparation_rechecks_destination_and_original_route(self):
        self.assertIn("let user=try UploadLibrary.destinationUser(expectedAccount,context:context,root:root)", MODEL)
        self.assertIn("$0.original.sourceHostID?.lowercased()==host", MODEL)
        self.assertIn("$0.original.owner.lowercased()==user.id", MODEL)
        self.assertIn("return try externalUser(account,context:context,stage:stage)", LIBRARY)
        self.assertIn("SQLITE_OPEN_READONLY", LIBRARY)
        self.assertIn("ConsoleAccountIdentity.matchesWorkerID(expectedAccount", LIBRARY)
