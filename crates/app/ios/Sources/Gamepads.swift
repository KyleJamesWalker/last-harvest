import GameController

/// Tells the game what each connected gamepad holds.
final class Gamepads {
    private var ids: [ObjectIdentifier: UInt32] = [:]
    private var nextID: UInt32 = 0

    func report() {
        let controllers = GCController.controllers()
        let present = Set(controllers.map(ObjectIdentifier.init))
        ids = ids.filter { present.contains($0.key) }
        for controller in controllers {
            guard let pad = controller.extendedGamepad else { continue }
            let key = ObjectIdentifier(controller)
            if ids[key] == nil {
                nextID += 1
                ids[key] = nextID
            }
            let buttons: [(GCControllerButtonInput?, Int)] = [
                (pad.dpad.up, LH_UP), (pad.dpad.down, LH_DOWN),
                (pad.dpad.left, LH_LEFT), (pad.dpad.right, LH_RIGHT),
                (pad.buttonA, LH_A), (pad.buttonB, LH_B),
                (pad.buttonX, LH_X), (pad.buttonY, LH_Y),
                (pad.leftShoulder, LH_L1), (pad.rightShoulder, LH_R1),
                (pad.leftTrigger, LH_L2), (pad.rightTrigger, LH_R2),
                (pad.buttonMenu, LH_START), (pad.buttonOptions, LH_SELECT),
            ].map { ($0.0, Int($0.1)) }
            let held = buttons.reduce(0) { $0 | ($1.0?.isPressed == true ? $1.1 : 0) }
            lh_pad(
                ids[key]!, "\(controller.vendorName ?? "") \(controller.productCategory)",
                UInt32(held), pad.leftThumbstick.xAxis.value, -pad.leftThumbstick.yAxis.value,
                pad.rightThumbstick.xAxis.value)
        }
    }
}
