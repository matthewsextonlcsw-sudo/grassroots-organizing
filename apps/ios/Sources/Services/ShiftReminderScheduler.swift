import Foundation
import UserNotifications

/// Zero-PII on-device local push reminder scheduler for volunteer shifts.
/// Schedules 24-hour and 2-hour alarms locally on iOS without any APNs token,
/// phone number, email address, or central push server — works 100% offline
/// and in Anonymous / Youth Mode.
enum ShiftReminderScheduler {
    static func requestPermission() async -> Bool {
        let center = UNUserNotificationCenter.current()
        do {
            return try await center.requestAuthorization(options: [.alert, .sound, .badge])
        } catch {
            return false
        }
    }

    /// Schedules local 24h and 2h reminders for a shift start date.
    static func scheduleShiftReminders(
        shiftId: String,
        eventTitle: String,
        shiftLabel: String,
        neighborhood: String,
        shiftStart: Date
    ) async -> Int {
        guard await requestPermission() else { return 0 }
        let center = UNUserNotificationCenter.current()
        let offsets: [(suffix: String, secondsBefore: TimeInterval, prefix: String)] = [
            ("24h", 24 * 3600, "Tomorrow"),
            ("2h", 2 * 3600, "In 2 hours"),
        ]
        var scheduled = 0
        for item in offsets {
            let fireDate = shiftStart.addingTimeInterval(-item.secondsBefore)
            guard fireDate > Date() else { continue }
            let content = UNMutableNotificationContent()
            content.title = "\(item.prefix): \(eventTitle)"
            content.body = "\(shiftLabel) • \(neighborhood)"
            content.sound = .default

            let comps = Calendar.current.dateComponents(
                [.year, .month, .day, .hour, .minute],
                from: fireDate
            )
            let trigger = UNCalendarNotificationTrigger(dateMatching: comps, repeats: false)
            let req = UNNotificationRequest(
                identifier: "grassroots-shift-\(shiftId)-\(item.suffix)",
                content: content,
                trigger: trigger
            )
            do {
                try await center.add(req)
                scheduled += 1
            } catch {
                continue
            }
        }
        return scheduled
    }

    static func cancelShiftReminders(shiftId: String) {
        UNUserNotificationCenter.current().removePendingNotificationRequests(withIdentifiers: [
            "grassroots-shift-\(shiftId)-24h",
            "grassroots-shift-\(shiftId)-2h",
        ])
    }
}
