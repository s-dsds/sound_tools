//! What a device needs to live in a node.

use plugin_host::Device;
use std::any::Any;

/// A device that comes from the main thread and in the end goes back there, as the very box that was put in.
pub trait NodeDevice: Device + Any + Send {
    /// The last call on the audio thread before the device goes back. It is not heard any more by then. Also called
    /// for one that never got to play, because its node was gone.
    fn stop(&mut self) {}
}

impl dyn NodeDevice {
    /// The type behind it, or the box as it was if that is another one.
    pub fn downcast<T: NodeDevice>(self: Box<Self>) -> Result<Box<T>, Box<dyn NodeDevice>> {
        let any: &dyn Any = &*self;
        if !any.is::<T>() {
            return Err(self);
        }
        let any: Box<dyn Any> = self;
        Ok(any.downcast().expect("just looked"))
    }
}
