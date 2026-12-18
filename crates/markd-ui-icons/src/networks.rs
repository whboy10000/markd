//! 网络拓扑图标库（draw.io stencils v19 的 `networks`，Apache 2.0）：57 个图标。
//!
//! 与 BPMN 白掩码图集不同，这些图标自带蓝/白配色，必须保留原色，
//! 因此走 `DataVizCache` 的 resvg 栅格化 + 纹理缓存通路，不做 currentColor 替换。
//! token 用文件名（稳定且唯一），显示名用 stencil 原名。

macro_rules! embed_networks {
    ($( ($name:expr, $label:expr, $file:expr) ),* $(,)?) => {
        /// 清单：(token, 显示名, 文件名)，顺序稳定。
        pub const NETWORKS: &[(&str, &str, &str)] = &[$(($name, $label, $file)),*];

        /// 按 token 取原始 SVG 字节；未知名称返回 None。
        pub fn networks_svg_bytes(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../../assets/networks-icons/", $file))),)*
                _ => None,
            }
        }
    };
}
embed_networks!(
    (
        "0000_Biometric_Reader",
        "Biometric Reader",
        "0000_Biometric_Reader.svg"
    ),
    (
        "0001_Business_Center",
        "Business Center",
        "0001_Business_Center.svg"
    ),
    ("0002_Cloud", "Cloud", "0002_Cloud.svg"),
    ("0003_Community", "Community", "0003_Community.svg"),
    ("0004_Comm_Link", "Comm Link", "0004_Comm_Link.svg"),
    ("0005_Copier", "Copier", "0005_Copier.svg"),
    ("0006_Desktop_PC", "Desktop PC", "0006_Desktop_PC.svg"),
    ("0007_DVR", "DVR", "0007_DVR.svg"),
    (
        "0008_External_Storage",
        "External Storage",
        "0008_External_Storage.svg"
    ),
    ("0009_Firewall", "Firewall", "0009_Firewall.svg"),
    ("0010_Gamepad", "Gamepad", "0010_Gamepad.svg"),
    ("0011_Hub", "Hub", "0011_Hub.svg"),
    ("0012_Laptop", "Laptop", "0012_Laptop.svg"),
    (
        "0013_Load_Balancer",
        "Load Balancer",
        "0013_Load_Balancer.svg"
    ),
    ("0014_Mail_Server", "Mail Server", "0014_Mail_Server.svg"),
    ("0015_Mainframe", "Mainframe", "0015_Mainframe.svg"),
    ("0016_Mobile", "Mobile", "0016_Mobile.svg"),
    ("0017_Modem", "Modem", "0017_Modem.svg"),
    ("0018_Monitor", "Monitor", "0018_Monitor.svg"),
    ("0019_NAS_Filer", "NAS Filer", "0019_NAS_Filer.svg"),
    ("0020_Patch_Panel", "Patch Panel", "0020_Patch_Panel.svg"),
    ("0021_PC", "PC", "0021_PC.svg"),
    ("0022_Phone_1", "Phone 1", "0022_Phone_1.svg"),
    ("0023_Phone_2", "Phone 2", "0023_Phone_2.svg"),
    ("0024_Printer", "Printer", "0024_Printer.svg"),
    ("0025_Proxy_Server", "Proxy Server", "0025_Proxy_Server.svg"),
    ("0026_Rack", "Rack", "0026_Rack.svg"),
    ("0027_Radio_Tower", "Radio Tower", "0027_Radio_Tower.svg"),
    ("0028_Router", "Router", "0028_Router.svg"),
    ("0029_Satellite", "Satellite", "0029_Satellite.svg"),
    (
        "0030_Satellite_Dish",
        "Satellite Dish",
        "0030_Satellite_Dish.svg"
    ),
    ("0031_Scanner", "Scanner", "0031_Scanner.svg"),
    ("0032_Secured", "Secured", "0032_Secured.svg"),
    (
        "0033_Security_Camera",
        "Security Camera",
        "0033_Security_Camera.svg"
    ),
    ("0034_Server", "Server", "0034_Server.svg"),
    (
        "0035_Server_Storage",
        "Server Storage",
        "0035_Server_Storage.svg"
    ),
    ("0036_Storage", "Storage", "0036_Storage.svg"),
    (
        "0037_Supercomputer",
        "Supercomputer",
        "0037_Supercomputer.svg"
    ),
    ("0038_Switch", "Switch", "0038_Switch.svg"),
    ("0039_Tablet", "Tablet", "0039_Tablet.svg"),
    ("0040_Tape_Storage", "Tape Storage", "0040_Tape_Storage.svg"),
    ("0041_Terminal", "Terminal", "0041_Terminal.svg"),
    ("0042_Unsecure", "Unsecure", "0042_Unsecure.svg"),
    (
        "0043_UPS_Enterprise",
        "UPS Enterprise",
        "0043_UPS_Enterprise.svg"
    ),
    ("0044_UPS_Small", "UPS Small", "0044_UPS_Small.svg"),
    ("0045_USB_Stick", "USB Stick", "0045_USB_Stick.svg"),
    ("0046_Users", "Users", "0046_Users.svg"),
    ("0047_User_Female", "User Female", "0047_User_Female.svg"),
    ("0048_User_Male", "User Male", "0048_User_Male.svg"),
    (
        "0049_Video_Projector",
        "Video Projector",
        "0049_Video_Projector.svg"
    ),
    (
        "0050_Video_Projector_Screen",
        "Video Projector Screen",
        "0050_Video_Projector_Screen.svg"
    ),
    ("0051_Virtual_PC", "Virtual PC", "0051_Virtual_PC.svg"),
    (
        "0052_Virtual_Server",
        "Virtual Server",
        "0052_Virtual_Server.svg"
    ),
    ("0053_Virus", "Virus", "0053_Virus.svg"),
    ("0054_Web_Server", "Web Server", "0054_Web_Server.svg"),
    ("0055_Wireless_Hub", "Wireless Hub", "0055_Wireless_Hub.svg"),
    (
        "0056_Wireless_Modem",
        "Wireless Modem",
        "0056_Wireless_Modem.svg"
    ),
);

/// 按 token 取英文显示名。
pub fn networks_label(name: &str) -> Option<&'static str> {
    NETWORKS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, label, _)| *label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_57_networks_embedded() {
        assert_eq!(NETWORKS.len(), 57);
        for (name, label, _) in NETWORKS {
            assert!(networks_svg_bytes(name).is_some(), "缺少嵌入的 SVG: {name}");
            assert_eq!(networks_label(name), Some(*label));
        }
        assert!(networks_svg_bytes("no-such-icon").is_none());
    }
}
