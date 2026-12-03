import MalacKit
import SwiftUI

/// What picking a point of a conversation does.
enum BranchAction: String, Identifiable {
    /// Goes back to before a prompt, to change it and send it again.
    case rewind
    /// Continues from a point in a new tab.
    case fork

    var id: String { rawValue }
}

/// The points of a conversation's branch in use, latest first.
struct BranchSheet: View {
    let session: DaemonSession
    let agentId: String
    let action: BranchAction
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var points: [ConversationPoint]?
    @State private var error: String?
    @State private var picking = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(points ?? []) { point in
                        Button {
                            Task { await pick(point) }
                        } label: {
                            PointRow(point: point)
                        }
                        .buttonStyle(.plain)
                    }
                    .listRowBackground(Palette.surface)
                } footer: {
                    if let error {
                        Text(error).foregroundStyle(Palette.red)
                    } else if points?.isEmpty == false {
                        Text(action == .rewind
                            ? "The conversation goes back to before the prompt you pick, so you can change it and send it again."
                            : "The conversation up to the point you pick continues in a new tab. This one stays as it is.")
                    }
                }
            }
            .malacList()
            .disabled(picking)
            .overlay {
                if points == nil, error == nil {
                    ProgressView()
                } else if points?.isEmpty == true {
                    ContentUnavailableView(action == .rewind ? "Nothing to go back to yet" : "Nothing to fork yet",
                                           systemImage: "arrow.triangle.branch")
                }
            }
            .navigationTitle(action == .rewind ? "Rewind" : "Fork")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
            .task { await load() }
        }
        .presentationDetents([.medium, .large])
    }

    private func load() async {
        do {
            let tree = try await session.api.tree(agentId)
            points = (action == .rewind ? tree.rewindPoints : tree.forkPoints).reversed()
        } catch DaemonError.http(404, _) {
            // A brand-new agent has no saved transcript yet.
            points = []
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func pick(_ point: ConversationPoint) async {
        picking = true
        defer { picking = false }
        do {
            switch action {
            case .rewind: try await session.rewind(agentId, to: point)
            case .fork: app.show(agent: try await session.fork(agentId, at: point))
            }
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}

private struct PointRow: View {
    let point: ConversationPoint

    var body: some View {
        Label {
            Text(text)
                .lineLimit(3)
                .foregroundStyle(point.kind == .prompt ? Palette.text : Palette.text2)
                .frame(maxWidth: .infinity, alignment: .leading)
        } icon: {
            Image(systemName: symbol).foregroundStyle(Palette.text3)
        }
        .font(.callout)
        .contentShape(Rectangle())
        .accessibilityValue(label)
    }

    private var text: String {
        let text = point.text.trimmingCharacters(in: .whitespacesAndNewlines)
        return text.isEmpty ? label : text
    }

    private var label: String {
        switch point.kind {
        case .prompt: "Prompt"
        case .answer: "Answer"
        case .stopped: "Stopped"
        case .compaction: "Conversation compacted"
        }
    }

    private var symbol: String {
        switch point.kind {
        case .prompt: "person"
        case .answer: "text.alignleft"
        case .stopped: "stop.circle"
        case .compaction: "arrow.down.right.and.arrow.up.left"
        }
    }
}
