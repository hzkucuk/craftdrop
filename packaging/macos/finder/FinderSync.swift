// CraftDrop's Finder extension: right-click files → CraftDrop → account →
// folder. The menu is built from the folder list CraftDrop keeps in
// ~/Library/Application Support/dev.hzkucuk.craftdrop/menu/folders.json; a
// click leaves a request in menu/requests and starts CraftDrop to carry it out.
import Cocoa
import FinderSync

private struct Choice: Decodable {
    let account: String
    let accountLabel: String
    let kind: String
    let path: String
    let display: String
}

private struct Cache: Decodable {
    let choices: [Choice]
    let recent: [Int]
}

private final class Node {
    let name: String
    var choice: Int?
    var children: [Node] = []
    init(_ name: String) { self.name = name }

    func child(_ name: String) -> Node {
        if let n = children.first(where: { $0.name == name }) { return n }
        let n = Node(name)
        children.append(n)
        return n
    }
}

private let pickOtherTag = -1
private let openAppTag = -2
private let recentLimit = 5

@objc(FinderSync)
class FinderSync: FIFinderSync {
    private var choices: [Choice] = []

    override init() {
        super.init()
        // Finder leaves this menu out in iCloud-synced folders (Desktop and
        // Documents when "Desktop & Documents Folders" is on); the Quick
        // Action covers those.
        FIFinderSyncController.default().directoryURLs = [URL(fileURLWithPath: "/")]
    }

    // The sandbox's home is the extension's container; the cache lives in the real one.
    private var realHome: URL {
        URL(fileURLWithPath: String(cString: getpwuid(getuid())!.pointee.pw_dir))
    }

    private var menuDir: URL {
        realHome.appendingPathComponent("Library/Application Support/dev.hzkucuk.craftdrop/menu")
    }

    private var appURL: URL {
        // CraftDrop.app/Contents/PlugIns/CraftDropFinder.appex
        Bundle.main.bundleURL.deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent()
    }

    private func selectedFiles() -> [URL] {
        (FIFinderSyncController.default().selectedItemURLs() ?? []).filter {
            (try? $0.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true
        }
    }

    override func menu(for menuKind: FIMenuKind) -> NSMenu? {
        guard menuKind == .contextualMenuForItems, !selectedFiles().isEmpty else { return nil }

        let cache = (try? Data(contentsOf: menuDir.appendingPathComponent("folders.json")))
            .flatMap { try? JSONDecoder().decode(Cache.self, from: $0) }
        choices = cache?.choices ?? []

        let sub = NSMenu(title: "CraftDrop")
        if choices.isEmpty {
            sub.addItem(item("Klasör listesi hazır değil: CraftDrop'u aç", tag: openAppTag))
        } else {
            let recent = (cache?.recent ?? []).filter { $0 < choices.count }.prefix(recentLimit)
            if !recent.isEmpty {
                let header = NSMenuItem(title: "Son kullanılanlar", action: nil, keyEquivalent: "")
                header.isEnabled = false
                sub.addItem(header)
                for i in recent {
                    sub.addItem(item("\(choices[i].display)  —  \(choices[i].accountLabel)", tag: i))
                }
                sub.addItem(.separator())
            }
            for (label, kind, root) in accountTrees() {
                let acc = NSMenuItem(title: "\(label)  ·  \(kind)", action: nil, keyEquivalent: "")
                acc.submenu = menu(for: root.children)
                sub.addItem(acc)
            }
        }
        sub.addItem(.separator())
        sub.addItem(item("Başka klasör seç…", tag: pickOtherTag))

        let top = NSMenuItem(title: "CraftDrop", action: nil, keyEquivalent: "")
        let icon = NSWorkspace.shared.icon(forFile: appURL.path)
        icon.size = NSSize(width: 16, height: 16)
        top.image = icon
        top.submenu = sub
        let menu = NSMenu(title: "")
        menu.addItem(top)
        return menu
    }

    private func item(_ title: String, tag: Int) -> NSMenuItem {
        let it = NSMenuItem(title: title, action: #selector(pick(_:)), keyEquivalent: "")
        it.target = self
        it.tag = tag
        return it
    }

    /// Accounts in the cache's order, each with its folders as a tree.
    private func accountTrees() -> [(String, String, Node)] {
        var order: [String] = []
        var roots: [String: (String, String, Node)] = [:]
        for (i, c) in choices.enumerated() {
            if roots[c.account] == nil {
                order.append(c.account)
                roots[c.account] = (c.accountLabel, c.kind, Node(""))
            }
            var node = roots[c.account]!.2
            for seg in c.display.split(separator: "/").map(String.init) where !seg.isEmpty {
                node = node.child(seg)
            }
            node.choice = i
        }
        return order.compactMap { roots[$0] }
    }

    /// A folder with subfolders opens a submenu whose first line sends to the folder itself.
    private func menu(for nodes: [Node]) -> NSMenu {
        let m = NSMenu(title: "")
        for n in nodes {
            if n.children.isEmpty {
                if let c = n.choice { m.addItem(item(n.name, tag: c)) }
                continue
            }
            let parent = NSMenuItem(title: n.name, action: nil, keyEquivalent: "")
            let sub = menu(for: n.children)
            if let c = n.choice {
                sub.insertItem(.separator(), at: 0)
                sub.insertItem(item("“\(n.name)” klasörüne aktar", tag: c), at: 0)
            }
            parent.submenu = sub
            m.addItem(parent)
        }
        return m
    }

    @objc func pick(_ sender: AnyObject?) {
        guard let tag = (sender as? NSMenuItem)?.tag else { return }
        if tag == openAppTag {
            launchApp(newInstance: false)
            return
        }
        let files = selectedFiles().map { $0.path }
        guard !files.isEmpty else { return }
        var request: [String: Any] = ["files": files, "created": Date().timeIntervalSince1970]
        if tag >= 0, tag < choices.count {
            request["account"] = choices[tag].account
            request["path"] = choices[tag].path
        }
        let dir = menuDir.appendingPathComponent("requests")
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let data = try JSONSerialization.data(withJSONObject: request)
            let name = "\(Int(Date().timeIntervalSince1970 * 1000))-\(UUID().uuidString).json"
            try data.write(to: dir.appendingPathComponent(name), options: .atomic)
        } catch {
            NSLog("CraftDrop: request not written: \(error)")
            return
        }
        launchApp(newInstance: true)
    }

    private func launchApp(newInstance: Bool) {
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.createsNewApplicationInstance = newInstance
        cfg.activates = true
        NSWorkspace.shared.openApplication(at: appURL, configuration: cfg) { _, error in
            if let error { NSLog("CraftDrop: launch failed: \(error)") }
        }
    }
}
