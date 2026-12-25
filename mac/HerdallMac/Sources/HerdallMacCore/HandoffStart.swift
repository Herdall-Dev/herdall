import Foundation

/// Starts an agent in a terminal window, in plan mode, with the handoff brief as its first message.
///
/// The brief itself has to be that message, not a path to it: Herdall then recognizes it in the new
/// session and carries the user's requests on, also into the next handoff.
public enum HandoffStart {
    /// The agent's command and the arguments before the message. Only agents that start
    /// interactively in plan mode and ask before they leave it.
    private static func command(for agent: AgentKind) -> (program: String, arguments: [String])? {
        switch agent {
        case .claude: return ("claude", ["--permission-mode", "plan"])
        case .antigravity: return ("agy", ["--mode", "plan", "-i"])
        default: return nil
        }
    }

    /// The command to look for on this Mac. Nil when the agent cannot be started this way.
    public static func program(for agent: AgentKind) -> String? {
        command(for: agent)?.program
    }

    /// The shell script a terminal opens. It removes itself and the brief before the agent starts,
    /// so neither stays on disk. Every value is quoted; nothing in it is read as shell code.
    public static func script(agent: AgentKind, programPath: String, folder: String, briefPath: String) -> String? {
        guard let command = command(for: agent) else { return nil }
        let start = ([programPath] + command.arguments).map(quoted).joined(separator: " ")
        return """
        #!/bin/sh
        brief=$(cat \(quoted(briefPath)))
        rm -f \(quoted(briefPath)) "$0"
        if [ -z "$brief" ]; then
          echo 'The brief is gone. Start again from Herdall.'
          exit 1
        fi
        if ! cd \(quoted(folder)); then
          echo 'The folder of this session could not be opened.'
          exit 1
        fi
        exec \(start) "$brief"

        """
    }

    /// Works on single code points: a quote followed by a combining mark is one `Character` to Swift,
    /// but still ends the string for the shell.
    static func quoted(_ text: String) -> String {
        var out = "'"
        for scalar in text.unicodeScalars {
            if scalar == "'" { out += "'\\''" } else { out.unicodeScalars.append(scalar) }
        }
        return out + "'"
    }

    /// Opens the script: the user's own choice for such files if it is a terminal, else Terminal.
    public static func terminalBundleId(defaultHandler: String?) -> String {
        let terminals = ["com.apple.Terminal", "com.googlecode.iterm2", "com.mitchellh.ghostty"]
        return terminals.first { $0 == defaultHandler } ?? terminals[0]
    }
}
