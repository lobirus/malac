import MalacKit
import SwiftUI

/// Picks a folder on the daemon's machine: a recent one, or by browsing.
struct FolderPicker: View {
    let session: DaemonSession
    let title: String
    /// Starts something in the folder; the sheet closes when it has.
    let pick: (String) async throws -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var listing: FolderListing?
    @State private var error: String?
    @State private var picking = false

    var body: some View {
        NavigationStack {
            List {
                if let error {
                    Text(error).font(.footnote).foregroundStyle(Palette.red)
                }
                if let listing {
                    if listing.parent == nil, !session.state.recentFolders.isEmpty {
                        Section("Recent") {
                            ForEach(session.state.recentFolders, id: \.self) { path in
                                Button { open(path) } label: {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(Format.baseName(path)).foregroundStyle(Palette.text)
                                        Text(display(path)).font(.caption.monospaced()).foregroundStyle(Palette.text2)
                                            .lineLimit(1).truncationMode(.head)
                                    }
                                }
                            }
                        }
                        .listRowBackground(Palette.surface)
                    }
                    Section {
                        if let parent = listing.parent {
                            Button { Task { await load(parent) } } label: { Label("Up one folder", systemImage: "arrow.up") }
                        }
                        ForEach(listing.entries) { entry in
                            Button { Task { await load(entry.path) } } label: {
                                Label(entry.name, systemImage: "folder")
                            }
                        }
                    } header: {
                        Text(display(listing.path)).font(.caption.monospaced()).textCase(nil).lineLimit(1).truncationMode(.head)
                    } footer: {
                        if listing.entries.isEmpty { Text("No folders in here.") }
                    }
                    .listRowBackground(Palette.surface)
                    .foregroundStyle(Palette.text)
                }
            }
            .malacList()
            .disabled(picking)
            .overlay {
                if listing == nil, error == nil { ProgressView() }
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let listing {
                    Button { open(listing.path) } label: {
                        Text("Open \(Format.baseName(listing.path))").lineLimit(1).frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(Palette.primary)
                    .foregroundStyle(Palette.onPrimary)
                    .controlSize(.large)
                    .disabled(picking)
                    .padding(16)
                    .background(Palette.page)
                }
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
            .task { await load(nil) }
        }
    }

    private func display(_ path: String) -> String {
        Format.displayPath(path, home: session.state.daemon?.userHome)
    }

    private func load(_ path: String?) async {
        do {
            listing = try await session.api.folders(path)
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func open(_ path: String) {
        picking = true
        Task {
            defer { picking = false }
            do {
                try await pick(path)
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}
