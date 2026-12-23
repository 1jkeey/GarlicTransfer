import SwiftUI
import GarlicCore

struct SupporterMembershipCard:View {
    @Environment(\.garlicScreenPalette) private var palette
    @AppStorage("privacyMode") private var privacyMode=false
    let membership:SupporterMembership
    let accent:Color
    let dashboard:URL
    let preview:Bool
    var username:String?=nil
    var refreshAllowance:(()->Void)?=nil
    private var now:Date {Date()}
    private var isActive:Bool {membership.active(at:now)}
    private var isExpired:Bool {membership.expired(at:now)}
    private var allowanceExhausted:Bool {membership.jobAllowance?.exhausted == true}
    private var allowanceColor:Color {
        if allowanceExhausted {return .red}
        if membership.jobAllowance?.runningLow == true {return .orange}
        return membership.jobAllowance != nil ? .green : accent
    }
    private var planLabel:String {
        switch membership.plan {
        case .monthly:return "Monthly supporter"
        case .oneTime:return "One-time supporter"
        case .singleUse:return "Single-use priority"
        case .dayPass:return "24-hour Priority Pass"
        case .supporter:return "65-day Supporter"
        case .unknown:return "Supporter"
        }
    }
    private var dateLabel:String {
        if isExpired{return "Expired"}
        return "Current access ends"
    }
    var body:some View {
        VStack(spacing:13) {
            Image(systemName:"heart.fill").font(.system(size:34,weight:.semibold)).foregroundStyle(accent).accessibilityHidden(true)
            Text("Thank you for supporting GarlicSaves!").garlicFont(.headline,weight:.bold).multilineTextAlignment(.center).fixedSize(horizontal:false,vertical:true)
            if preview {
                Label("Supporter preview · sample data",systemImage:"eye").garlicFont(.caption,weight:.medium).foregroundStyle(.secondary)
            }
            if let username,!preview,!privacyMode {Text(username).garlicFont(.subheadline,weight:.medium).foregroundStyle(.secondary)}
            HStack(spacing:6){
                Image(systemName:allowanceExhausted ? "exclamationmark.circle.fill" : (isExpired ? "clock.badge.exclamationmark" : (isActive ? "checkmark.seal.fill" : "questionmark.circle"))).accessibilityHidden(true)
                Text(LocalizedStringKey(allowanceExhausted ? "Job allowance used up" : (isExpired ? "Priority expired" : (isActive ? "Priority active" : (membership.confirmedActive == false ? "Priority inactive" : "Status unavailable")))))
            }.garlicFont(.subheadline,weight:.semibold).foregroundStyle(allowanceExhausted ? Color.red : (isExpired ? Color.orange : accent))
            Text(LocalizedStringKey(planLabel)).garlicFont(.subheadline).foregroundStyle(.secondary)
            if membership.jobAllowance != nil {
                allowanceView
            } else if let days=membership.daysRemaining(at:now) {
                Group { if days==0 {Text("0 days")} else if days==1 {Text("\(days) day")} else {Text("\(days) days")} }
                    .font(.system(size:34,weight:.bold,design:.rounded)).monospacedDigit()
                    .padding(.top,3)
                Text(LocalizedStringKey(isExpired ? "Access has ended" : "Remaining in current period")).garlicFont(.caption).foregroundStyle(.secondary)
                if let fraction=membership.remainingFraction(at:now) {
                    ProgressView(value:fraction).tint(accent).accessibilityLabel("Current membership time remaining")
                }
            }
            Divider().padding(.vertical,2)
            if let date=membership.expiresAt {
                LabeledContent(LocalizedStringKey(dateLabel)){Text(date,format:.dateTime.month(.abbreviated).day().year()).font(.subheadline.monospacedDigit())}
            }
            if !isExpired,membership.automaticRenewal==true,let renewal=membership.nextRenewal {
                LabeledContent("Scheduled renewal"){Text(renewal,format:.dateTime.month(.abbreviated).day().year()).font(.subheadline.monospacedDigit())}
            }
            if membership.plan == .monthly || (membership.plan == .unknown && membership.automaticRenewal != nil) {
                LabeledContent("Automatic renewal") {
                    Label(LocalizedStringKey(membership.renewalLabel),systemImage:membership.automaticRenewal==true ? "checkmark.circle.fill" : (membership.automaticRenewal==false ? "xmark.circle" : "questionmark.circle"))
                        .foregroundStyle(membership.automaticRenewal==true ? Color.green : .secondary)
                }.garlicFont(.subheadline)
            }
            HStack(alignment:.top,spacing:8) {
                Image(systemName:"info.circle").foregroundStyle(accent).garlicFont(.caption)
                    .accessibilityHidden(true)
                Text(LocalizedStringKey(renewalNote)).garlicFont(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal:false,vertical:true)
            }.frame(maxWidth:.infinity,alignment:.leading)
                .padding(12).background(accent.opacity(0.08),in:RoundedRectangle(cornerRadius:10))
            Divider().padding(.vertical,2)
            VStack(alignment:.leading,spacing:12) {
                Text(LocalizedStringKey(isExpired || !isActive ? "Supporter benefits" : "Your priority benefits")).garlicFont(.subheadline,weight:.semibold)
                benefit("Priority queue",symbol:"bolt.fill")
                benefit("Faster decryption & encryption",symbol:"timer")
                if let allowance=membership.jobAllowance {
                    benefit("\(allowance.limit) successful API jobs, including PPR. Failed jobs do not count toward your allowance.",symbol:"ticket.fill")
                } else {
                    benefit("Service capacity and limits may vary.",symbol:"infinity")
                }
            }.frame(maxWidth:.infinity,alignment:.leading)
            if membership.plan == .oneTime || membership.plan == .singleUse || membership.plan == .dayPass || membership.plan == .supporter || membership.automaticRenewal==false || isExpired {
                Link(destination:URL(string:"https://garlicsaves.com/donate/priority")!) {
                    Text(LocalizedStringKey(allowanceExhausted ? "Get Priority" : "Renew support")).garlicFont(.subheadline,weight:.semibold).frame(maxWidth:.infinity).frame(minHeight:32)
                }.buttonStyle(.borderedProminent).tint(palette.button ?? accent).controlSize(.small).buttonBorderShape(.roundedRectangle(radius:10)).disabled(preview)
            }
            Link(destination:dashboard) {
                Label("GarlicSaves dashboard",systemImage:"arrow.up.right").garlicFont(.subheadline,weight:.medium).frame(maxWidth:.infinity)
            }.buttonStyle(.bordered).tint(palette.button ?? accent).buttonBorderShape(.roundedRectangle(radius:10))
        }.frame(maxWidth:.infinity).padding(.vertical,12)
    }
    private var allowanceView:some View {
        VStack(spacing:8) {
            if let allowance=membership.jobAllowance {
                Text(allowance.remaining.formatted())
                    .font(.system(size:34,weight:.bold,design:.rounded)).monospacedDigit()
                    .foregroundStyle(allowanceColor).padding(.top,3)
                Text("API jobs remaining").garlicFont(.subheadline,weight:.medium)
                ProgressView(value:allowance.remainingFraction).tint(allowanceColor)
                    .accessibilityLabel("API job allowance")
                    .accessibilityValue("\(allowance.remaining.formatted()) / \(allowance.limit.formatted())")
                LabeledContent("API jobs used",value:"\(allowance.used.formatted()) / \(allowance.limit.formatted())")
                    .garlicFont(.caption).foregroundStyle(.secondary)
                if allowance.runningLow {
                    Label("Running low on API jobs",systemImage:"exclamationmark.triangle.fill")
                        .garlicFont(.caption,weight:.semibold).foregroundStyle(Color.orange)
                }
            } else {
                Text("Job allowance unavailable").garlicFont(.subheadline).foregroundStyle(.secondary)
            }
            if let refreshAllowance,!preview {
                Button(action:refreshAllowance) {
                    Label("Refresh allowance",systemImage:"arrow.clockwise")
                        .garlicFont(.caption,weight:.medium)
                }.buttonStyle(.borderless)
            }
        }.frame(maxWidth:.infinity)
    }
    private var renewalNote:String {
        if isExpired{return "Renew your support on GarlicSaves if you wish to continue priority access."}
        if membership.plan == .singleUse {
            if allowanceExhausted {return "Your single-use allowance is exhausted. Get Priority to continue submitting priority jobs."}
            if membership.jobAllowance?.runningLow == true {return "Only a few successful jobs remain. Renew priority before starting more work."}
            if membership.jobAllowance != nil {return "Jobs count as successful API operations, including PPR, not individual saves."}
            return "Check GarlicSaves for your remaining job allowance."
        }
        if membership.plan == .dayPass {return "This 24-hour pass does not renew. Get another pass when it expires."}
        if membership.plan == .supporter {return "This 65-day Supporter plan does not renew. Renew manually to continue priority access."}
        if membership.plan == .oneTime{return "This plan does not renew automatically. Renew manually to continue priority access."}
        switch membership.automaticRenewal {
        case true?:return "Your plan renews automatically. Manage billing on GarlicSaves."
        case false?:return "Automatic renewal is off. Access continues until the end of the current paid period."
        case nil:return "Automatic renewal has not been verified. Check your billing provider for the current status."
        }
    }
    private func benefit(_ label:String,symbol:String)->some View {
        HStack(spacing:10){
            Image(systemName:symbol).foregroundStyle(isExpired ? Color.secondary : accent).frame(width:24).accessibilityHidden(true)
            Text(LocalizedStringKey(label)).garlicFont(.subheadline)
        }.accessibilityElement(children:.combine)
    }
}
