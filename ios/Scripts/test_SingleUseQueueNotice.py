"""Verify allowance placement without changing queue admission or local backends."""
import unittest
from pathlib import Path

SOURCE = (Path(__file__).resolve().parents[1] / "App" / "GarlicTransferApp.swift").read_text()


class SingleUseQueueNoticeTests(unittest.TestCase):
    def test_existing_four_queue_locations_use_shared_notice(self):
        self.assertEqual(SOURCE.count("FreeQueueNotice(model:model)"), 4)
        self.assertEqual(SOURCE.count("if model.showHostedSaveQueueNotice ||"), 2)
        self.assertEqual(SOURCE.count("model.showTransferQueueNotice ||"), 2)

    def test_notice_uses_server_allowance_and_preserves_preview(self):
        notice = SOURCE.split("struct FreeQueueNotice:View", 1)[1]
        self.assertIn("if let account=model.singleUseQueueAccount,!updates.previewsNonPriority", notice)
        self.assertIn("return account?.singleUseAllowance", notice)
        self.assertIn("if let previewMembership {return previewMembership.jobAllowance}", notice)
        self.assertIn("if previewMembership == nil", notice)
        self.assertIn("Supporter preview · sample data", notice)
        self.assertIn("allowance.remainingFraction", notice)
        self.assertIn("allowance.exhausted", notice)
        self.assertIn("allowance.runningLow", notice)
        self.assertIn("Date().timeIntervalSince(checked)<300", notice)

    def test_free_notice_reflects_live_queue_status(self):
        notice = SOURCE.split("struct FreeQueueNotice:View", 1)[1].split("struct SingleUseQueueNotice:View", 1)[0]
        free = notice.split("private var freeNotice:some View", 1)[1]
        self.assertNotIn("The free queue is suspended until further notice. Priority access is required.", free)
        self.assertIn("let closed=model.freeQueueClosed", free)
        self.assertIn("let count=model.freeQueueCount", free)
        self.assertIn("let blocked=model.freeQueueCapacityBlocked", free)
        self.assertIn('closed == true ? "Free queue closed"', free)
        self.assertIn('blocked ? "Free queue is full"', free)
        self.assertIn('known ? "Free queue open"', free)
        self.assertIn('"Checking queue…"', free)
        self.assertIn('"Free queue status unavailable"', free)
        self.assertIn("FreeQueuePolicy.limit", free)
        self.assertIn("Double(min(count,FreeQueuePolicy.limit))", free)
        self.assertIn("if blocked {", free)
        self.assertNotIn('Link("Get Priority"', free.split("if blocked {", 1)[0])
        self.assertIn('Link("Get Priority"', free.split("if blocked {", 1)[1])

    def test_visibility_keeps_local_worker_and_transfer_oracle_separate(self):
        self.assertIn("officialHostedQueue && !useLocalWorker && (!hasVerifiedPriority || singleUseQueueAccount != nil)", SOURCE)
        self.assertIn("officialHostedQueue && !useLocalTransferOracle && (!hasVerifiedPriority || singleUseQueueAccount != nil)", SOURCE)
        self.assertIn("var showTransferFreeQueueNotice:Bool {officialHostedQueue && !useLocalTransferOracle && !hasVerifiedPriority}", SOURCE)

    def test_experimental_preview_plans_have_separate_controls(self):
        root = Path(__file__).resolve().parents[1]
        view = (root / "App" / "WorkflowUtilities.swift").read_text().split("struct ExperimentalView:View", 1)[1]
        monitor = (root / "App" / "AppUpdatesView.swift").read_text()
        self.assertIn('previewLabel("Monthly Priority"', view)
        self.assertIn('previewLabel("One-time Priority"', view)
        self.assertIn('previewLabel("Single-use priority"', view)
        self.assertIn("setSupporterPreviewPlan(.oneTime,enabled:$0)", view)
        self.assertIn("setSupporterPreviewPlan(.singleUse,enabled:$0)", view)
        self.assertIn("guard developerAccessGranted else{return}", monitor.split("func setSupporterPreviewPlan", 1)[1].split("var supporterPreviewMembership", 1)[0])
        self.assertIn("if supporterPreviewEnabled {nonPriorityPreviewEnabled=false}", monitor)
        self.assertIn("if nonPriorityPreviewEnabled {supporterPreviewEnabled=false}", monitor)
        self.assertIn("in:0...20", view)
        self.assertIn("in:0...30", view)
