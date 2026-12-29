import AVFoundation
import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        configurationForConnecting session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        config.delegateClass = SceneDelegate.self
        return config
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private var game: GameViewController? { window?.rootViewController as? GameViewController }

    func scene(
        _ scene: UIScene, willConnectTo session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = GameViewController()
        window.makeKeyAndVisible()
        self.window = window
    }

    func sceneDidBecomeActive(_ scene: UIScene) { game?.resume() }
    func sceneWillResignActive(_ scene: UIScene) { game?.pause() }
}

final class GameViewController: UIViewController {
    private let canvas = GameView()
    private var link: CADisplayLink?
    private var started = false
    private var rumbling = false
    private let haptics = UIImpactFeedbackGenerator(style: .medium)
    private let pads = Gamepads()

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .all }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        canvas.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(canvas)
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            canvas.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            canvas.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            canvas.topAnchor.constraint(equalTo: safe.topAnchor),
            canvas.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        started = start() && canvas.start() && lh_gl_start()
        if !started { showFailure() }
    }

    private func start() -> Bool {
        let files = FileManager.default
        guard let pack = Bundle.main.path(forResource: "game_data", ofType: "pak"),
            let home = files.urls(for: .applicationSupportDirectory, in: .userDomainMask).first,
            let documents = files.urls(for: .documentDirectory, in: .userDomainMask).first
        else { return false }
        return lh_start(
            pack, home.appendingPathComponent("Last Harvest").path,
            documents.appendingPathComponent("screenshots").path,
            Locale.preferredLanguages.first ?? "en")
    }

    private func showFailure() {
        let label = UILabel()
        label.text = "Last Harvest could not start. Please reinstall it."
        label.textColor = .white
        label.textAlignment = .center
        label.numberOfLines = 0
        label.frame = view.bounds.insetBy(dx: 40, dy: 40)
        label.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(label)
    }

    func resume() {
        guard started, link == nil else { return }
        try? AVAudioSession.sharedInstance().setCategory(.soloAmbient)
        try? AVAudioSession.sharedInstance().setActive(true)
        lh_resume()
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    func pause() {
        guard let link else { return }
        link.invalidate()
        self.link = nil
        rumbling = false
        lh_pause()
        UIApplication.shared.isIdleTimerDisabled = false
        try? AVAudioSession.sharedInstance().setActive(false)
    }

    @objc private func tick(_ link: CADisplayLink) {
        let fps = Float(lh_frame_rate())
        if link.preferredFrameRateRange.preferred != fps {
            link.preferredFrameRateRange = CAFrameRateRange(
                minimum: min(30, fps), maximum: fps, preferred: fps)
        }
        UIApplication.shared.isIdleTimerDisabled = true
        pads.report()
        canvas.draw()
        let rumble = lh_rumbling()
        if rumble && !rumbling { haptics.impactOccurred() }
        rumbling = rumble
    }
}
