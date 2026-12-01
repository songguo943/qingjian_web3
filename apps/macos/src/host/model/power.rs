//! 读取 macOS 当前供电与低电量模式状态，给知意的「自动」性能模式按电源动态选档（零轮询）。

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_foundation::NSProcessInfo;
use qingjian_core::ChoiceTier;
use qingjian_platform::ZhiyiTier;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> *const c_void;
    fn IOPSGetProvidingPowerSourceType(blob: *const c_void) -> *const CFString;
}

/// 当前是否由电池供电（台式机或外接电源返回 `false`）。
pub fn on_battery() -> bool {
    // SAFETY: Copy 规则，返回的电源信息快照由这里经 CFRetained 释放；
    // ProvidingPowerSourceType 返回的字符串归快照所有，只读不释放。
    unsafe {
        let Some(blob) = NonNull::new(IOPSCopyPowerSourcesInfo().cast_mut()) else {
            return false;
        };
        let blob: CFRetained<CFType> = CFRetained::from_raw(blob.cast());
        IOPSGetProvidingPowerSourceType(CFRetained::as_ptr(&blob).as_ptr().cast())
            .as_ref()
            .is_some_and(|source| source.to_string() == "Battery Power")
    }
}

/// 系统是否开启了 macOS「低电量模式」。
pub fn low_power_mode() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

/// 结合当前电源与低电量状态解析知意实际运行的档位。
pub fn resolve_tier(tier: ZhiyiTier) -> ChoiceTier {
    if tier == ZhiyiTier::Auto {
        tier.resolve(on_battery(), low_power_mode())
    } else {
        tier.choice_tier()
    }
}

#[cfg(test)]
mod tests {
    use super::{low_power_mode, on_battery, resolve_tier};
    use qingjian_core::ChoiceTier;
    use qingjian_platform::ZhiyiTier;

    #[test]
    fn power_queries_succeed_and_resolve_valid_tier() {
        let battery = on_battery();
        let low_power = low_power_mode();
        let resolved = resolve_tier(ZhiyiTier::Auto);
        let expected = ZhiyiTier::Auto.resolve(battery, low_power);
        assert_eq!(resolved, expected);
        assert_eq!(resolve_tier(ZhiyiTier::Saver), ChoiceTier::Saver);
        assert_eq!(resolve_tier(ZhiyiTier::Balanced), ChoiceTier::Balanced);
        assert_eq!(resolve_tier(ZhiyiTier::Accurate), ChoiceTier::Accurate);
    }
}
