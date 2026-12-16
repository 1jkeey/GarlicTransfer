import XCTest
@testable import GarlicCore

final class GarlicSavesAccountTests:XCTestCase {
    private func decode(_ text:String)throws->GarlicSavesAccount {
        try JSONDecoder().decode(GarlicSavesAccount.self,from:Data(text.utf8))
    }
    func testOwnerExample()throws {
        let account=try decode(#"{"username":"example","supporter":true,"supporter_until":"2026-12-21T00:00:00Z","subscription_type":"monthly","auto_renew":true,"next_renewal":"2026-12-21T00:00:00Z"}"#)
        let now=try XCTUnwrap(GarlicSavesAccount.date("2026-12-03T00:00:00Z"))
        XCTAssertTrue(account.activePriority(at:now))
        let membership=try XCTUnwrap(account.membership(at:now))
        XCTAssertEqual(membership.daysRemaining(at:now),18)
        XCTAssertEqual(membership.renewalLabel,"On")
        XCTAssertEqual(membership.nextRenewal,membership.expiresAt)
        XCTAssertNil(membership.remainingFraction(at:now))
        let expired=now.addingTimeInterval(30*86400)
        XCTAssertFalse(account.activePriority(at:expired))
        XCTAssertTrue(try XCTUnwrap(account.membership(at:expired)).expired(at:expired))
    }
    func testRegularAndNullableBilling()throws {
        let regular=try decode(#"{"username":"regular","supporter":false,"supporter_until":null,"subscription_type":null,"auto_renew":null,"next_renewal":null}"#)
        XCTAssertFalse(regular.activePriority())
        XCTAssertNil(regular.membership())
        let unknown=try decode(#"{"username":"priority","supporter":true,"supporter_until":null,"subscription_type":"monthly","auto_renew":null,"next_renewal":null}"#)
        XCTAssertTrue(unknown.activePriority())
        XCTAssertEqual(unknown.membership()?.renewalLabel,"Not verified")
        XCTAssertNil(unknown.membership()?.daysRemaining(at:Date()))
    }
    func testOneTimeAndCanceled()throws {
        let now=try XCTUnwrap(GarlicSavesAccount.date("2026-12-03T00:00:00Z"))
        let once=try decode(#"{"username":"one","supporter":true,"supporter_until":"2026-12-21T00:00:00.000Z","subscription_type":"one_time","auto_renew":false,"next_renewal":null}"#)
        XCTAssertEqual(once.membership(at:now)?.renewalLabel,"Not applicable")
        let canceled=try decode(#"{"username":"monthly","supporter":true,"supporter_until":"2026-12-21T00:00:00Z","subscription_type":"monthly","auto_renew":false,"next_renewal":null}"#)
        XCTAssertEqual(canceled.membership(at:now)?.renewalLabel,"Off")
        let malformed=try decode(#"{"username":"bad","supporter":true,"supporter_until":"bad"}"#)
        XCTAssertFalse(malformed.activePriority(at:now))
    }
    func testDayPassAndSupporterUseTheirOwnEntitlements()throws {
        let now=try XCTUnwrap(GarlicSavesAccount.date("2026-12-16T00:00:00Z"))
        let dayPass=try decode(#"{"username":"day","supporter":true,"supporter_until":"2026-12-17T00:00:00Z","subscription_type":"day_pass","limits":{"single_use_job_limit":100,"single_use_jobs_used":60,"single_use_jobs_remaining":40}}"#)
        XCTAssertTrue(dayPass.activePriority(at:now))
        XCTAssertFalse(dayPass.isSingleUse)
        XCTAssertEqual(dayPass.membership(at:now)?.plan,.dayPass)
        XCTAssertEqual(dayPass.membership(at:now)?.jobAllowance?.remaining,40)
        XCTAssertFalse(dayPass.allowsParallelSaveJobs(at:now))
        let exhausted=try decode(#"{"username":"day","supporter":true,"supporter_until":"2026-12-17T00:00:00Z","subscription_type":"day_pass","limits":{"single_use_job_limit":100,"single_use_jobs_used":100,"single_use_jobs_remaining":0}}"#)
        XCTAssertFalse(exhausted.activePriority(at:now))
        XCTAssertEqual(exhausted.membership(at:now)?.plan,.dayPass)
        XCTAssertTrue(try XCTUnwrap(exhausted.membership(at:now)?.jobAllowance).exhausted)
        let template=#"{"username":"paid","supporter":true,"supporter_until":"2027-02-19T00:00:00Z","subscription_type":"TYPE","limits":{"single_use_job_limit":100,"single_use_jobs_used":100,"single_use_jobs_remaining":0}}"#
        for type in ["monthly","one_time","supporter"] {
            let account=try decode(template.replacingOccurrences(of:"TYPE",with:type))
            XCTAssertTrue(account.activePriority(at:now),type)
            XCTAssertNil(account.membership(at:now)?.jobAllowance,type)
            XCTAssertTrue(account.allowsParallelSaveJobs(at:now),type)
            if type == "supporter" {XCTAssertEqual(account.membership(at:now)?.plan,.supporter)}
        }
    }
    func testSingleUsePriorityRequiresServerEntitlement()throws {
        let active=try decode(#"{"username":"single","supporter":true,"supporter_until":null,"subscription_type":"single_use"}"#)
        XCTAssertTrue(active.activePriority())
        XCTAssertTrue(active.isSingleUse)
        XCTAssertEqual(active.membership()?.plan,.singleUse)
        XCTAssertFalse(active.allowsParallelSaveJobs())
        XCTAssertNil(active.membership()?.daysRemaining(at:Date()))
        let exhausted=try decode(#"{"username":"single","supporter":false,"subscription_type":"single_use"}"#)
        XCTAssertFalse(exhausted.activePriority())
        XCTAssertFalse(exhausted.allowsParallelSaveJobs())
        XCTAssertNil(exhausted.membership())
        let thirty=try decode(#"{"username":"paid","supporter":true,"subscription_type":"one_time"}"#)
        XCTAssertTrue(thirty.allowsParallelSaveJobs())
    }
    func testSingleUseAllowanceUsesServerCounts()throws {
        let account=try decode(#"{"username":"single","supporter":true,"limits":{"single_use_job_limit":20,"single_use_jobs_used":17,"single_use_jobs_remaining":3}}"#)
        let allowance=try XCTUnwrap(account.singleUseAllowance)
        XCTAssertTrue(account.isSingleUse)
        XCTAssertEqual(allowance.limit,20)
        XCTAssertEqual(allowance.used,17)
        XCTAssertEqual(allowance.remaining,3)
        XCTAssertEqual(allowance.remainingFraction,0.15,accuracy:0.001)
        XCTAssertTrue(allowance.runningLow)
        XCTAssertEqual(account.membership()?.jobAllowance,allowance)
        XCTAssertFalse(account.allowsParallelSaveJobs())
    }
    func testExhaustedAllowanceRemainsVisible()throws {
        for supporter in ["true","false"] {
            let account=try decode("{\"username\":\"single\",\"supporter\":"+supporter+",\"limits\":{\"single_use_job_limit\":20,\"single_use_jobs_used\":20,\"single_use_jobs_remaining\":0}}")
            XCTAssertFalse(account.activePriority())
            XCTAssertTrue(try XCTUnwrap(account.membership()?.jobAllowance).exhausted)
        }
    }
    func testInvalidOrUnavailableAllowanceNeverFabricatesCounts()throws {
        for limits in ["null","{}",#""bad""#,#"{"single_use_job_limit":20,"single_use_jobs_used":17,"single_use_jobs_remaining":9}"#,#"{"single_use_job_limit":0,"single_use_jobs_used":0,"single_use_jobs_remaining":0}"#] {
            let account=try decode("{\"username\":\"single\",\"supporter\":true,\"subscription_type\":\"single_use\",\"limits\":"+limits+"}")
            XCTAssertTrue(account.activePriority())
            XCTAssertNil(account.singleUseAllowance)
        }
        let monthly=try decode(#"{"username":"paid","supporter":true,"subscription_type":"monthly","limits":{"single_use_job_limit":20,"single_use_jobs_used":20,"single_use_jobs_remaining":0}}"#)
        XCTAssertTrue(monthly.activePriority())
        XCTAssertNil(monthly.membership()?.jobAllowance)
        XCTAssertFalse(SingleUseJobAllowance(limit:20,used:16,remaining:4)!.runningLow)
    }
    func testAuthorizationRequiresLiveVerification() {
        typealias State = GarlicSavesAuthorizationState
        XCTAssertEqual(State.resolve(hasCredentials:false,checking:false,verified:false,rejected:false,unavailable:false),.missing)
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:false,verified:false,rejected:false,unavailable:false),.unavailable)
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:true,verified:false,rejected:false,unavailable:false),.checking)
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:true,verified:true,rejected:false,unavailable:false),.checking)
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:false,verified:true,rejected:false,unavailable:false),.verified)
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:false,verified:false,rejected:true,unavailable:true),.rejected)
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:false,verified:false,rejected:false,unavailable:true),.unavailable)
    }
    func testRejectedAuthorizationStaysBlockedWhileChecking() {
        typealias State=GarlicSavesAuthorizationState
        XCTAssertEqual(State.resolve(hasCredentials:true,checking:true,verified:false,rejected:true,unavailable:true),.rejected)
        XCTAssertFalse(State.allowsRemoteWork(hasCredentials:true,rejected:true))
        XCTAssertFalse(State.allowsRemoteWork(hasCredentials:false,rejected:false))
        XCTAssertTrue(State.allowsRemoteWork(hasCredentials:true,rejected:false))
        XCTAssertTrue(State.isInstallationMismatch(WorkerError.http(403,State.installationMismatchMessage)))
        XCTAssertFalse(State.isInstallationMismatch(WorkerError.http(403,"Operation denied")))
        XCTAssertTrue(State.needsAccountVerification(WorkerError.http(403,"Operation denied")))
        XCTAssertFalse(State.needsAccountVerification(URLError(.notConnectedToInternet)))
        let pairing=WorkerPairingJobInterrupted(job:Job(job_id:"accepted",job_token:nil),reason:"Forbidden",authorizationRelated:true)
        XCTAssertTrue(State.needsAccountVerification(pairing))
    }
    func testAuthorizationRejectionIsNotNetworkFailure() {
        XCTAssertTrue(GarlicSavesAuthorizationState.isRejection(WorkerError.http(401,"Unauthorized")))
        XCTAssertTrue(GarlicSavesAuthorizationState.isRejection(WorkerError.http(403,"Forbidden")))
        for code in [404,429,500,502,503] {
            XCTAssertFalse(GarlicSavesAuthorizationState.isRejection(WorkerError.http(code,"Unavailable")))
        }
        XCTAssertFalse(GarlicSavesAuthorizationState.isRejection(URLError(.notConnectedToInternet)))
    }
}
