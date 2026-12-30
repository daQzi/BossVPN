import AppKit
import BossVPNCore
import SwiftUI

struct VPNModeView: View {
    @Bindable var store: AppStore
    @State private var pendingMode: VPNMode?

    var body: some View {
        HStack(spacing: 8) {
            Text("内核")
                .font(JF.Typography.caption.weight(.semibold))
                .foregroundStyle(JF.Palette.secondary)
            HStack(spacing: 2) {
                ForEach(VPNMode.allCases, id: \.rawValue) { mode in
                    let selected = store.vpnMode == mode
                    Button {
                        guard !selected else { return }
                        if store.canChangeMode { store.vpnMode = mode }
                        else { pendingMode = mode }
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: mode == .openVPN ? "shield" : "point.3.connected.trianglepath.dotted")
                            Text(mode.rawValue)
                        }
                        .font(JF.Typography.caption.weight(.semibold))
                        .padding(.horizontal, 13)
                        .frame(height: 32)
                        .foregroundStyle(selected ? JF.Palette.stage : JF.Palette.secondary)
                        .background(selected ? JF.Palette.ink : Color.clear, in: Capsule())
                        .contentShape(Capsule())
                    }
                    .buttonStyle(JewelPressStyle())
                    .disabled(store.isBusy || store.isInstallingDaemon || store.snapshot.status == .disconnecting)
                    .accessibilityAddTraits(selected ? .isSelected : [])
                }
            }
            .padding(3)
            .background(JF.Palette.well, in: Capsule())
        }
        .alert("切换到 \(pendingMode?.rawValue ?? "")？", isPresented: Binding(
            get: { pendingMode != nil }, set: { if !$0 { pendingMode = nil } }
        ), presenting: pendingMode) { mode in
            Button("取消", role: .cancel) {}
            Button("断开并切换") {
                Task {
                    await store.disconnect()
                    if store.canChangeMode && store.isConnectedToDaemon { store.vpnMode = mode }
                }
            }
        } message: { _ in
            Text("将先断开 \(store.vpnMode.rawValue)，现有内网连接会中断。切换后可登录或连接新线路。")
        }
    }
}

struct FrpAccountView: View {
    @Bindable var store: AppStore
    @State private var username = UserDefaults.standard.string(forKey: "frpUsername") ?? ""
    @State private var password = ""
    @State private var pendingDirectory: URL?
    @State private var confirmInsecure = false
    @State private var editingAccount = false
    @State private var signingIn = false
    @State private var loginError: String?
    @FocusState private var focusPassword: Bool

    private var needsLogin: Bool {
        editingAccount || !store.hasFrpSession || store.snapshot.lastError?.contains("重新登录") == true
    }

    var body: some View {
        JewelPlate(padding: 18) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    JewelSwatch(family: .teal, systemImage: "person.badge.shield.checkmark", size: 38)
                    if store.snapshot.frpActive == nil {
                        Text("更新后台服务后即可使用 FRP")
                            .font(JF.Typography.body)
                        Spacer()
                        SelectorChip(title: "更新守护服务", disabled: !store.canChangeMode) {
                            Task { await store.installDaemonWithAdminPrompt() }
                        }
                    } else if !store.frpInstalled {
                        Text("选择含 frp-connect、frpc 和 frp-vpn 的组件目录")
                            .font(JF.Typography.body)
                        Spacer()
                        SelectorChip(title: "安装 FRP 组件", disabled: !store.canChangeMode) { selectFolder() }
                    } else {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(needsLogin ? "FRP 账号" : (username.isEmpty ? "已有 FRP 会话" : username))
                                .font(JF.Typography.rowTitle)
                                .lineLimit(1)
                            Text(needsLogin ? "使用公司分配的个人账号，密码仅用于本次登录" : "已找到本机登录记录，连接时自动验证是否有效")
                                .font(JF.Typography.caption)
                                .foregroundStyle(JF.Palette.secondary)
                        }
                        Spacer()
                        if !needsLogin {
                            SelectorChip(title: "重新登录", disabled: store.isBusy) {
                                editingAccount = true
                                loginError = nil
                            }
                            connectButton
                        }
                        Menu {
                            Button("更换 FRP 组件") { selectFolder() }
                            if editingAccount && store.hasFrpSession {
                                Button("使用已有会话") {
                                    username = UserDefaults.standard.string(forKey: "frpUsername") ?? ""
                                    editingAccount = false
                                    password = ""
                                    loginError = nil
                                }
                            }
                        } label: {
                            Image(systemName: "ellipsis.circle")
                                .font(.system(size: 18))
                                .frame(width: 30, height: 32)
                        }
                        .menuStyle(.borderlessButton)
                        .menuIndicator(.hidden)
                        .fixedSize()
                        .help("FRP 组件与账号")
                        .disabled(store.isBusy)
                    }
                }
                if store.frpInstalled && store.snapshot.frpActive != nil {
                    if needsLogin {
                        HStack(spacing: 10) {
                            JewelTextField(placeholder: "FRP 账号", text: $username)
                                .onSubmit { focusPassword = true }
                            JewelSecureField(placeholder: "FRP 密码", text: $password)
                                .focused($focusPassword)
                                .onSubmit { submit() }
                            connectButton
                        }
                        .disabled(store.isBusy)
                    }
                    HStack(spacing: 8) {
                        Toggle("跳过服务器证书校验", isOn: Binding(
                            get: { store.frpInsecure },
                            set: { value in
                                if value { confirmInsecure = true } else { store.frpInsecure = false }
                            }
                        ))
                        .disabled(store.isBusy)
                        Text(store.frpInsecure ? "无法验证服务器身份，退出应用后恢复校验" : "默认验证服务器身份")
                            .foregroundStyle(store.frpInsecure ? JF.Palette.amberGold : JF.Palette.tertiary)
                        Spacer()
                    }
                    .font(JF.Typography.caption)
                    .foregroundStyle(JF.Palette.secondary)
                    .alert("跳过服务器身份验证？", isPresented: $confirmInsecure) {
                        Button("取消", role: .cancel) {}
                        Button("确认跳过", role: .destructive) { store.frpInsecure = true }
                    } message: {
                        Text("登录和连接将无法验证服务器身份。请先核对公司的服务地址和组件来源，优先使用可信证书。")
                    }
                    if let loginError {
                        Label(loginError, systemImage: "exclamationmark.circle")
                            .font(JF.Typography.caption)
                            .foregroundStyle(JF.Palette.amberGold)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .foregroundStyle(JF.Palette.ink)
        }
        .onDisappear { password = "" }
        .onChange(of: store.frpInsecure) { loginError = nil }
        .alert("安装 FRP 组件？", isPresented: Binding(
            get: { pendingDirectory != nil }, set: { if !$0 { pendingDirectory = nil } }
        ), presenting: pendingDirectory) { directory in
            Button("取消", role: .cancel) {}
            Button("安装") { Task { await store.installFrp(from: directory) } }
        } message: { directory in
            Text("将从 \(directory.path) 安装三个程序。连接时它们会以管理员权限设置路由与 DNS。请先向管理员核对安装包来源。")
        }
    }

    private var connectButton: some View {
        PrimaryPillButton(
            title: signingIn ? "正在登录…" : (needsLogin ? "登录并连接" : "连接 FRP VPN"),
            systemImage: "lock.shield",
            isLoading: store.isBusy,
            disabled: !store.canChangeMode || (needsLogin && (username.isEmpty || password.isEmpty)),
            height: 40
        ) { submit() }
        .frame(width: 162)
    }

    private func submit() {
        guard store.canChangeMode else { return }
        guard needsLogin else {
            Task { await store.connect() }
            return
        }
        guard !username.isEmpty && !password.isEmpty else { return }
        loginError = nil
        signingIn = true
        let account = username
        let secret = password
        password = ""
        Task {
            defer { signingIn = false }
            do {
                try await store.loginAndConnectFrp(username: account, password: secret)
                editingAccount = false
            } catch {
                loginError = error.localizedDescription
                focusPassword = true
            }
        }
    }

    private func selectFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "选择组件目录"
        guard panel.runModal() == .OK, let folder = panel.url else { return }
        let missing = FrpClient.tools.filter { !FileManager.default.fileExists(atPath: folder.appendingPathComponent($0).path) }
        guard missing.isEmpty else {
            store.showToast("目录缺少 \(missing.joined(separator: "、"))", isError: true)
            return
        }
        pendingDirectory = folder
    }
}
