import Foundation

public enum SupporterPreviewPlan:String,CaseIterable,Sendable {
    case monthly="Monthly · auto-renews"
    case oneTime="One-time · 30 days"
    case canceled="Monthly · renewal off"
    case unknown="Monthly · renewal unknown"
    case singleUse="Single-use · 50 jobs"
    case dayPass="24-hour pass · 100 jobs"
    case supporter="Supporter · 65 days"
}

/// The server counts successful API operations, not individual saves.
public struct SingleUseJobAllowance:Equatable,Sendable {
    public let limit:Int
    public let used:Int
    public let remaining:Int
    public init?(limit:Int,used:Int,remaining:Int) {
        guard limit>0,used>=0,remaining>=0,remaining<=limit,used==limit-remaining else{return nil}
        self.limit=limit;self.used=used;self.remaining=remaining
    }
    public var remainingFraction:Double {Double(remaining)/Double(limit)}
    public var exhausted:Bool {remaining==0}
    public var runningLow:Bool {remaining>0 && remaining<=3}
}

public struct SupporterMembership:Sendable {
    public enum Plan:Sendable {case monthly,oneTime,singleUse,dayPass,supporter,unknown}
    public let plan:Plan
    public let expiresAt:Date?
    public let automaticRenewal:Bool?
    public let periodStart:Date?
    public let nextRenewal:Date?
    public let confirmedActive:Bool?
    public let jobAllowance:SingleUseJobAllowance?
    public init(plan:Plan,expiresAt:Date?,automaticRenewal:Bool?,periodStart:Date?=nil,nextRenewal:Date?=nil,confirmedActive:Bool?=nil,jobAllowance:SingleUseJobAllowance?=nil) {
        self.plan=plan;self.expiresAt=expiresAt;self.automaticRenewal=automaticRenewal;self.periodStart=periodStart
        self.nextRenewal=nextRenewal;self.confirmedActive=confirmedActive;self.jobAllowance=jobAllowance
    }
    public func active(at now:Date)->Bool {
        if confirmedActive==false{return false}
        return expiresAt.map{$0>now} ?? (confirmedActive==true)
    }
    public func daysRemaining(at now:Date)->Int? {
        guard let expiresAt else{return nil}
        return max(0,Int(ceil(expiresAt.timeIntervalSince(now)/86400)))
    }
    public func remainingFraction(at now:Date)->Double? {
        guard let start=periodStart,let end=expiresAt,end>start else{return nil}
        return max(0,min(1,end.timeIntervalSince(now)/end.timeIntervalSince(start)))
    }
    public func expired(at now:Date)->Bool {expiresAt.map{$0<=now} ?? false}
    public var renewalLabel:String {
        if plan == .oneTime || plan == .singleUse || plan == .dayPass || plan == .supporter {return "Not applicable"}
        switch automaticRenewal {case true?:return "On";case false?:return "Off";case nil:return "Not verified"}
    }
    public static func preview(plan:SupporterPreviewPlan,days:Int,now:Date=Date(),jobsRemaining:Int=20)->Self {
        let end=now.addingTimeInterval(Double(max(0,min(30,days)))*86400)
        let start=end.addingTimeInterval(-30*86400)
        switch plan {
        case .monthly:return .init(plan:.monthly,expiresAt:end,automaticRenewal:true,periodStart:start,nextRenewal:end)
        case .oneTime:return .init(plan:.oneTime,expiresAt:end,automaticRenewal:false,periodStart:start)
        case .canceled:return .init(plan:.monthly,expiresAt:end,automaticRenewal:false,periodStart:start)
        case .unknown:return .init(plan:.monthly,expiresAt:end,automaticRenewal:nil,periodStart:start)
        case .singleUse:
            let remaining=max(0,min(50,jobsRemaining))
            return .init(plan:.singleUse,expiresAt:nil,automaticRenewal:false,confirmedActive:remaining>0,
                         jobAllowance:SingleUseJobAllowance(limit:50,used:50-remaining,remaining:remaining))
        case .dayPass:
            let remaining=max(0,min(100,jobsRemaining))
            return .init(plan:.dayPass,expiresAt:now.addingTimeInterval(86400),automaticRenewal:false,periodStart:now,confirmedActive:remaining>0,
                         jobAllowance:SingleUseJobAllowance(limit:100,used:100-remaining,remaining:remaining))
        case .supporter:
            return .init(plan:.supporter,expiresAt:now.addingTimeInterval(65*86400),automaticRenewal:false,periodStart:now)
        }
    }
}


/// Account information returned by GET /api/v1/account for the current worker key.
/// Billing fields may be null. Never infer renewal or a period start from expiry.
public struct GarlicSavesAccount:Decodable,Sendable {
    public let username:String
    public let supporter:Bool
    public let supporter_until:String?
    public let subscription_type:String?
    public let auto_renew:Bool?
    public let next_renewal:String?
    private struct Limits:Decodable,Sendable {
        let single_use_job_limit:Int?
        let single_use_jobs_used:Int?
        let single_use_jobs_remaining:Int?
    }
    private let limits:Limits?
    private enum CodingKeys:String,CodingKey {
        case username,supporter,supporter_until,subscription_type,auto_renew,next_renewal,limits
    }
    public init(from decoder:Decoder)throws {
        let c=try decoder.container(keyedBy:CodingKeys.self)
        username=try c.decode(String.self,forKey:.username)
        supporter=try c.decode(Bool.self,forKey:.supporter)
        supporter_until=try c.decodeIfPresent(String.self,forKey:.supporter_until)
        subscription_type=try c.decodeIfPresent(String.self,forKey:.subscription_type)
        auto_renew=try c.decodeIfPresent(Bool.self,forKey:.auto_renew)
        next_renewal=try c.decodeIfPresent(String.self,forKey:.next_renewal)
        // An absent or malformed optional quota must not break account authorization.
        limits=try? c.decodeIfPresent(Limits.self,forKey:.limits)
    }
    public var singleUseAllowance:SingleUseJobAllowance? {
        guard let limit=limits?.single_use_job_limit,let used=limits?.single_use_jobs_used,
              let remaining=limits?.single_use_jobs_remaining else{return nil}
        return SingleUseJobAllowance(limit:limit,used:used,remaining:remaining)
    }

    public static func date(_ raw:String?)->Date? {
        guard let raw else{return nil}
        let formatter=ISO8601DateFormatter()
        if let parsed=formatter.date(from:raw){return parsed}
        formatter.formatOptions=[.withInternetDateTime,.withFractionalSeconds]
        return formatter.date(from:raw)
    }
    public func activePriority(at now:Date=Date())->Bool {
        guard supporter,!((isSingleUse || isDayPass) && singleUseAllowance?.exhausted == true) else{return false}
        guard let expiration=supporter_until else{return true}
        return Self.date(expiration).map{$0>now} ?? false
    }
    private var normalizedSubscriptionType:String? {
        subscription_type?.lowercased().replacingOccurrences(of:"-",with:"_").replacingOccurrences(of:" ",with:"_")
    }
    public var isSingleUse:Bool {
        if ["single_use","singleuse"].contains(normalizedSubscriptionType ?? "") {return true}
        if isDayPass || isSupporter {return false}
        // Positive, consistent single-use limits also identify quota accounts
        // when older responses omit the subscription type. Explicit timed plans
        // take precedence so historical quota fields cannot disable paid time.
        if ["monthly","one_time","onetime","one_off","oneoff"].contains(normalizedSubscriptionType ?? "") {return false}
        return singleUseAllowance != nil
    }
    public var isDayPass:Bool {
        normalizedSubscriptionType == "day_pass"
    }
    public var isSupporter:Bool {
        normalizedSubscriptionType == "supporter"
    }
    public func allowsParallelSaveJobs(at now:Date=Date())->Bool {
        activePriority(at:now) && !isSingleUse && !isDayPass
    }
    public func membership(at now:Date=Date())->SupporterMembership? {
        let expiry=Self.date(supporter_until)
        // Show a previous supporter only if the server supplies an actual past expiry.
        guard activePriority(at:now) || expiry.map({$0<=now})==true || ((isSingleUse || isDayPass) && singleUseAllowance != nil) else{return nil}
        let plan:SupporterMembership.Plan
        if isSingleUse {plan = .singleUse}
        else if isDayPass {plan = .dayPass}
        else if isSupporter {plan = .supporter}
        else {
            switch normalizedSubscriptionType {
            case "monthly":plan = .monthly
            case "one_time","onetime","one_off","oneoff":plan = .oneTime
            default:plan = .unknown
            }
        }
        return .init(plan:plan,expiresAt:expiry,automaticRenewal:auto_renew,
                     nextRenewal:Self.date(next_renewal),confirmedActive:activePriority(at:now),
                     jobAllowance:(isSingleUse || isDayPass) ? singleUseAllowance : nil)
    }
}
