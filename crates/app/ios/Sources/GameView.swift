import OpenGLES
import UIKit

/// The surface the game draws on, and the fingers on it.
final class GameView: UIView {
    override class var layerClass: AnyClass { CAEAGLLayer.self }

    private var context: EAGLContext?
    private var framebuffer: GLuint = 0
    private var color: GLuint = 0
    private var depth: GLuint = 0
    private var size: (width: GLint, height: GLint) = (0, 0)
    private var fingers: [UITouch: Int32] = [:]
    private var nextFinger: Int32 = 0

    func start() -> Bool {
        isMultipleTouchEnabled = true
        contentScaleFactor = UIScreen.main.nativeScale
        guard let layer = layer as? CAEAGLLayer, let context = EAGLContext(api: .openGLES3),
            EAGLContext.setCurrent(context)
        else { return false }
        layer.isOpaque = true
        layer.drawableProperties = [
            kEAGLDrawablePropertyRetainedBacking: false,
            kEAGLDrawablePropertyColorFormat: kEAGLColorFormatRGBA8,
        ]
        glGenFramebuffers(1, &framebuffer)
        glGenRenderbuffers(1, &color)
        glGenRenderbuffers(1, &depth)
        self.context = context
        return true
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        size = (0, 0)
    }

    /// Takes the layer's current size, as after a turn of the device.
    private func resize(_ context: EAGLContext) -> Bool {
        guard let layer = layer as? CAEAGLLayer else { return false }
        glBindFramebuffer(GLenum(GL_FRAMEBUFFER), framebuffer)
        glBindRenderbuffer(GLenum(GL_RENDERBUFFER), color)
        guard context.renderbufferStorage(Int(GL_RENDERBUFFER), from: layer) else { return false }
        glFramebufferRenderbuffer(
            GLenum(GL_FRAMEBUFFER), GLenum(GL_COLOR_ATTACHMENT0), GLenum(GL_RENDERBUFFER), color)
        glGetRenderbufferParameteriv(
            GLenum(GL_RENDERBUFFER), GLenum(GL_RENDERBUFFER_WIDTH), &size.width)
        glGetRenderbufferParameteriv(
            GLenum(GL_RENDERBUFFER), GLenum(GL_RENDERBUFFER_HEIGHT), &size.height)
        glBindRenderbuffer(GLenum(GL_RENDERBUFFER), depth)
        glRenderbufferStorage(
            GLenum(GL_RENDERBUFFER), GLenum(GL_DEPTH_COMPONENT24), size.width, size.height)
        glFramebufferRenderbuffer(
            GLenum(GL_FRAMEBUFFER), GLenum(GL_DEPTH_ATTACHMENT), GLenum(GL_RENDERBUFFER), depth)
        return glCheckFramebufferStatus(GLenum(GL_FRAMEBUFFER)) == GLenum(GL_FRAMEBUFFER_COMPLETE)
    }

    func draw() {
        guard let context, EAGLContext.setCurrent(context), bounds.width > 0 else { return }
        if size.width == 0, !resize(context) {
            size = (0, 0)
            return
        }
        glBindFramebuffer(GLenum(GL_FRAMEBUFFER), framebuffer)
        lh_frame(size.width, size.height)
        glBindRenderbuffer(GLenum(GL_RENDERBUFFER), color)
        context.presentRenderbuffer(Int(GL_RENDERBUFFER))
    }

    private func send(_ touches: Set<UITouch>, _ phase: Int32) {
        for touch in touches {
            if phase == 0 {
                nextFinger &+= 1
                fingers[touch] = nextFinger
            }
            guard let id = fingers[touch] else { continue }
            let at = touch.location(in: self)
            lh_touch(
                phase, id, Float(at.x * contentScaleFactor), Float(at.y * contentScaleFactor))
            if phase == 2 { fingers[touch] = nil }
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) { send(touches, 0) }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { send(touches, 1) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { send(touches, 2) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        send(touches, 2)
    }
}
