import MalacKit
import SwiftUI

/// Where a push in the sessions stack leads. The wire calls a session a workspace.
enum Route: Hashable {
    case workspace(String)
    case tab(String)
    case agent(String)
    case newAgent(tab: String)
    case job(String)
}

/// Sessions → workspaces and their tabs → agents → conversation.
struct WorkspacesTab: View {
    @Environment(AppModel.self) private var app
    @State private var path: [Route] = []

    var body: some View {
        NavigationStack(path: $path) {
            SessionContent { session in
                WorkspaceList(session: session) { workspace, tab in
                    path = [.workspace(workspace), .tab(tab), .newAgent(tab: tab)]
                }
                    .navigationDestination(for: Route.self) { route in
                        destination(route, session: session)
                    }
            }
            .navigationTitle(app.session?.daemon.name ?? "Sessions")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) { DaemonMenu() }
            }
        }
        .onChange(of: app.destination) { _, destination in
            guard let destination else { return }
            path = [.agent(destination.agent)]
            app.destination = nil
        }
        .onChange(of: app.session?.daemon.id) { path = [] }
    }

    @ViewBuilder
    private func destination(_ route: Route, session: DaemonSession) -> some View {
        switch route {
        case .workspace(let id):
            WorkspaceScreen(session: session, workspaceId: id) { tab in
                path = [.workspace(id), .tab(tab), .newAgent(tab: tab)]
            }
        case .tab(let id): TabScreen(session: session, tabId: id)
        case .agent(let id): AgentScreen(session: session, agentId: id, tabId: nil).id(id)
        case .newAgent(let tab): AgentScreen(session: session, agentId: nil, tabId: tab)
        case .job(let id): JobLogView(session: session, jobId: id)
        }
    }
}

/// Switches between paired daemons from the navigation bar.
struct DaemonMenu: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        if app.daemons.count > 1 {
            Menu {
                Picker("Daemon", selection: Binding(get: { app.selected?.id }, set: { id in
                    app.select(app.daemons.first { $0.id == id })
                })) {
                    ForEach(app.daemons) { Text($0.name).tag(Optional($0.id)) }
                }
            } label: {
                Label("Switch daemon", systemImage: "server.rack")
            }
        }
    }
}

private struct WorkspaceList: View {
    let session: DaemonSession
    let started: (_ workspace: String, _ tab: String) -> Void
    @State private var picking = false

    var body: some View {
        let state = session.state
        List {
            ForEach(state.workspaces.sorted { ($0.updated ?? .distantPast) > ($1.updated ?? .distantPast) }) { workspace in
                NavigationLink(value: Route.workspace(workspace.id)) {
                    WorkspaceRow(workspace: workspace, phase: state.phase(of: workspace), current: workspace.id == state.workspace?.id)
                }
            }
            .listRowBackground(Palette.surface)
        }
        .malacList()
        .overlay {
            if state.isLoaded, state.workspaces.isEmpty {
                ContentUnavailableView("No sessions yet", systemImage: "square.stack.3d.up",
                                       description: Text("Start one with the button above."))
            } else if !state.isLoaded {
                ProgressView()
            }
        }
        .refreshable { session.reconnectNow() }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button { picking = true } label: { Label("New session", systemImage: "plus") }
                    .disabled(!session.isOnline)
            }
        }
        .sheet(isPresented: $picking) {
            FolderPicker(session: session, title: "New session") { folder in
                let new = try await session.newSession(in: folder)
                started(new.workspace, new.tab)
            }
        }
    }
}

private struct WorkspaceRow: View {
    let workspace: WorkspaceSummary
    let phase: Phase
    let current: Bool

    var body: some View {
        HStack(spacing: 12) {
            StatusDot(phase: phase)
            VStack(alignment: .leading, spacing: 2) {
                Text(workspace.name.isEmpty ? "Session" : workspace.name).font(.body.weight(.medium))
                Text(detail).font(.footnote).foregroundStyle(Palette.text2)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    private var detail: String {
        var parts = [Format.plural(workspace.tabs, "tab")]
        if !workspace.folders.isEmpty { parts.insert(Format.plural(workspace.folders.count, "workspace"), at: 0) }
        if workspace.running > 0 { parts.append("\(workspace.running) running") }
        if phase == .awaitingApproval { parts.append("needs approval") }
        if let updated = workspace.updated { parts.append(updated.formatted(.relative(presentation: .named))) }
        return parts.joined(separator: " · ")
    }
}
