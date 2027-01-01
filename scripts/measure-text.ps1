$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/native.ps1"

$probe = Join-Path $env:RUNNER_TEMP 'adapter'
New-Item -ItemType Directory -Path "$probe/src" | Out-Null
@'
[package]
name = "adapter"
version = "0.0.0"
edition = "2021"

[dependencies]
ash = "0.38.0"
'@ | Set-Content "$probe/Cargo.toml"
@'
fn main() {
    unsafe {
        let entry = ash::Entry::load().unwrap();
        let instance = entry.create_instance(&ash::vk::InstanceCreateInfo::default(), None).unwrap();
        for device in instance.enumerate_physical_devices().unwrap() {
            let properties = instance.get_physical_device_properties(device);
            println!("Vulkan adapter: {:?}", properties.device_name_as_c_str().unwrap());
        }
        instance.destroy_instance(None);
    }
}
'@ | Set-Content "$probe/src/main.rs"
cargo run --offline --manifest-path "$probe/Cargo.toml"

$case = foreach ($step in Get-Content windows.test.contract) {
    $step
    if ($step -like '* as blank') {
        '  remember screenshot "stage" at 102 101 size 24 1 as row'
        '  remember screenshot "stage" at 102 101 size 1 21 as column'
    }
    if ($step -like '* as lettering') {
        foreach ($x in 100..104) {
            foreach ($y in 99..103) {
                "  remember screenshot ""stage"" at $x $y size 24 21 as x$($x)y$y"
            }
        }
    }
    if ($step -like '* as committed') {
        foreach ($within in 0, 48, 96, 160) {
            foreach ($x in 100..104) {
                foreach ($y in 99..103) {
                    "  expect screenshot ""stage"" at 102 101 size 24 21 matches x$($x)y$y within $within"
                }
            }
        }
    }
    if ($step -like '* as lettering' -or $step -like '* as committed') {
        foreach ($y in 98..124) {
            "  expect screenshot ""stage"" at 102 $y size 24 1 matches row within 96"
        }
        foreach ($x in 100..129) {
            "  expect screenshot ""stage"" at $x 101 size 1 21 matches column within 96"
        }
    }
}
$case | Set-Content "$env:RUNNER_TEMP/measure.test.contract"
for ($i = 0; $i -lt $case.Count; $i++) { "$($i + 1) $($case[$i])" }
Invoke-Exact test windows "$env:RUNNER_TEMP/measure.test.contract"
