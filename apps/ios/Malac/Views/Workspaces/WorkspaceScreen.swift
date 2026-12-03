import MalacKit
import SwiftUI

/// The tabs of one session, by workspace. Opening it switches the connection to it.
struct WorkspaceScreen: View {
    let session: DaemonSession
    let workspaceId: String
    let started: (_ tab: String) -> Void
    @State private var picking = false

    var body: some View {
        let state = session.state
        let view = state.workspace?.id == workspaceId ? state.workspace : nil
        List {
            if let view {
                ForEach(view.groups) { group in
                    Section {
                        ForEach(group.tabs) { tab in
                            NavigationLink(value: Route.tab(tab.id)) {
                                TabRow(tab: tab, phase: state.phase(of: tab), agents: state.agents(of: tab).count,
                                       active: tab.id == view.activeTab)
                            }
                        }
                    } header: {
                        GroupHeader(group: group, home: state.daemon?.userHome) {
                            Task { await newTab(in: group.path) }
                        }
                        .disabled(!session.isOnline)
                    }
                }
                .listRowBackground(Palette.surface)
            }
        }
        .malacList()
        .overlay {
            if view == nil {
                ProgressView()
            } else if view?.tabs.isEmpty == true {
                ContentUnavailableView("No tabs", systemImage: "folder", description: Text("Open a folder with the button above."))
            }
        }
        .navigationTitle(view?.name ?? state.workspaces.first { $0.id == workspaceId }?.name ?? "Session")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button { picking = true } label: { Label("Open folder", systemImage: "folder.badge.plus") }
                    .disabled(!session.isOnline || view == nil)
            }
        }
        .sheet(isPresented: $picking) {
            FolderPicker(session: session, title: "Open folder") { folder in
                started(try await session.newTab(in: folder, workspace: workspaceId))
            }
        }
        .onAppear { session.open(workspace: workspaceId) }
    }

    private func newTab(in folder: String) async {
        do {
            started(try await session.newTab(in: folder, workspace: workspaceId))
        } catch {
            session.notice = .init(level: .error, text: error.localizedDescription)
        }
    }
}

private struct GroupHeader: View {
    let group: TabGroup
    let home: String?
    let newTab: () -> Void

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(group.name).font(.subheadline.weight(.semibold)).foregroundStyle(Palette.text)
                Text(Format.displayPath(group.path, home: home))
                    .font(.caption.monospaced())
                    .foregroundStyle(Palette.text2)
                    .lineLimit(1)
                    .truncationMode(.head)
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 0)
            Button(action: newTab) {
                Image(systemName: "plus").frame(width: 44, height: 44)
            }
            .foregroundStyle(Palette.text)
            .accessibilityLabel("New tab in \(group.name)")
        }
        .textCase(nil)
    }
}

private struct TabRow: View {
    let tab: WorkspaceTab
    let phase: Phase
    let agents: Int
    let active: Bool

    var body: some View {
        HStack(spacing: 12) {
            StatusDot(phase: phase)
            VStack(alignment: .leading, spacing: 2) {
                Text(tab.name.isEmpty ? Format.baseName(tab.cwd) : tab.name).font(.body.weight(.medium))
                Text([Format.plural(agents, "agent"), tab.mode.title, phase == .idle ? nil : phase.label].compactMap { $0 }.joined(separator: " · "))
                    .font(.caption)
                    .foregroundStyle(Palette.text3)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}
