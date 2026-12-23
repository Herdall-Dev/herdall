import Foundation

// Update check. Runs only when the user asks; Herdall never calls home by itself.
extension MacAppModel {
    func checkForUpdates() async {
        guard updateCheckState != .checking else { return }
        updateCheckState = .checking

        let endpoint = ProcessInfo.processInfo.environment["HERDALL_RELEASES_API_URL"]
            ?? "https://api.github.com/repos/Herdall-Dev/herdall-releases/releases/latest"
        guard let url = URL(string: endpoint) else {
            updateCheckState = .failed("The update address is not valid.")
            return
        }

        var req = URLRequest(url: url, timeoutInterval: 8)
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("HerdallMac/\(appVersion)", forHTTPHeaderField: "User-Agent")

        do {
            let (data, resp) = try await URLSession.shared.data(for: req)
            guard let http = resp as? HTTPURLResponse else {
                updateCheckState = .failed("The update server sent something unexpected.")
                return
            }
            if http.statusCode == 404 {
                updateCheckState = .upToDate(appVersion)
                return
            }
            guard (200...299).contains(http.statusCode) else {
                updateCheckState = .failed("The update server answered with error \(http.statusCode).")
                return
            }
            struct GitHubRelease: Decodable {
                let tagName: String
                let htmlUrl: String
                enum CodingKeys: String, CodingKey {
                    case tagName = "tag_name"
                    case htmlUrl = "html_url"
                }
            }
            let release = try JSONDecoder().decode(GitHubRelease.self, from: data)
            let remoteVersion = release.tagName.trimmingCharacters(in: .whitespacesAndNewlines)
                .replacingOccurrences(of: "^v", with: "", options: .regularExpression)
            if Self.isNewerVersion(remoteVersion, than: appVersion),
               let downloadUrl = URL(string: release.htmlUrl) {
                updateCheckState = .available(version: remoteVersion, url: downloadUrl)
            } else {
                updateCheckState = .upToDate(appVersion)
            }
        } catch {
            updateCheckState = .failed("Could not reach the update server.")
        }
    }

    static func isNewerVersion(_ remote: String, than current: String) -> Bool {
        let parse: (String) -> [Int] = { raw in
            raw.split(separator: ".").map { part in
                Int(part.prefix { $0.isNumber }) ?? 0
            }
        }
        let r = parse(remote)
        let c = parse(current)
        let count = max(r.count, c.count)
        for idx in 0..<count {
            let rv = idx < r.count ? r[idx] : 0
            let cv = idx < c.count ? c[idx] : 0
            if rv != cv { return rv > cv }
        }
        return false
    }
}
