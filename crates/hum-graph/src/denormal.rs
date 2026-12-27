//! Numbers too small to hear are many times slower to compute with. While a guard lives, the processor of this
//! thread takes them for zero.

pub(crate) struct NoDenormals {
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    saved: u64,
}

impl NoDenormals {
    pub fn begin() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            let mut before: u32 = 0;
            // SAFETY: these two only move the control register from and to the given 32 bits; it is part of every x86_64.
            unsafe {
                std::arch::asm!("stmxcsr [{}]", in(reg) &mut before, options(nostack, preserves_flags));
                // Bit 15: small results become zero. Bit 6: so do small operands.
                let zeroing: u32 = before | 0x8040;
                std::arch::asm!("ldmxcsr [{}]", in(reg) &zeroing, options(nostack, preserves_flags, readonly));
            }
            Self { saved: u64::from(before) }
        }
        #[cfg(target_arch = "aarch64")]
        {
            let before: u64;
            // SAFETY: reading and writing this register is always allowed. Bit 24 makes small numbers zero.
            unsafe {
                std::arch::asm!("mrs {}, fpcr", out(reg) before, options(nomem, nostack, preserves_flags));
                std::arch::asm!("msr fpcr, {}", in(reg) before | (1 << 24), options(nomem, nostack, preserves_flags));
            }
            Self { saved: before }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        Self {}
    }
}

impl Drop for NoDenormals {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        {
            let before = self.saved as u32;
            // SAFETY: puts back what `begin` found, also the flags of past exceptions, which nobody looks at.
            unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &before, options(nostack, readonly)) };
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: puts back what `begin` found.
        unsafe {
            std::arch::asm!("msr fpcr, {}", in(reg) self.saved, options(nomem, nostack, preserves_flags))
        };
    }
}
