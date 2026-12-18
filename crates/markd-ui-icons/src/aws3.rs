//! AWS 云服务图标库（draw.io stencils v19 的 `aws3`，Apache 2.0）：293 个图标。
//!
//! 与 BPMN 白掩码图集不同，这些图标自带蓝/黑/白配色，必须保留原色，
//! 因此走 `DataVizCache` 的 resvg 栅格化 + 纹理缓存通路，不做 currentColor 替换。
//! token 用文件名（稳定且唯一），显示名用 stencil 原名。

macro_rules! embed_aws3 {
    ($( ($name:expr, $label:expr, $file:expr) ),* $(,)?) => {
        /// 清单：(token, 显示名, 文件名)，顺序稳定。
        pub const AWS3: &[(&str, &str, &str)] = &[$(($name, $label, $file)),*];

        /// 按 token 取原始 SVG 字节；未知名称返回 None。
        pub fn aws3_svg_bytes(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../../assets/aws3-icons/", $file))),)*
                _ => None,
            }
        }
    };
}
embed_aws3!(
    ("0000_Action", "Action", "0000_Action.svg"),
    ("0001_Actuator", "Actuator", "0001_Actuator.svg"),
    ("0002_Add_On", "Add On", "0002_Add_On.svg"),
    ("0003_Agent", "Agent", "0003_Agent.svg"),
    ("0004_Alarm", "Alarm", "0004_Alarm.svg"),
    (
        "0005_Alexa_Enabled_Device",
        "Alexa Enabled Device",
        "0005_Alexa_Enabled_Device.svg"
    ),
    ("0006_Alexa_Skill", "Alexa Skill", "0006_Alexa_Skill.svg"),
    (
        "0007_Alexa_Smart_Home_Skill",
        "Alexa Smart Home Skill",
        "0007_Alexa_Smart_Home_Skill.svg"
    ),
    (
        "0008_Alexa_Voice_Service",
        "Alexa Voice Service",
        "0008_Alexa_Voice_Service.svg"
    ),
    ("0009_AMI", "AMI", "0009_AMI.svg"),
    ("0010_Android", "Android", "0010_Android.svg"),
    ("0011_API_Gateway", "API Gateway", "0011_API_Gateway.svg"),
    ("0012_Application", "Application", "0012_Application.svg"),
    (
        "0013_Application_Discovery_Service",
        "Application Discovery Service",
        "0013_Application_Discovery_Service.svg"
    ),
    (
        "0014_Application_Load_Balancer",
        "Application Load Balancer",
        "0014_Application_Load_Balancer.svg"
    ),
    ("0015_Apps", "Apps", "0015_Apps.svg"),
    ("0016_AppStream", "AppStream", "0016_AppStream.svg"),
    ("0017_Archive", "Archive", "0017_Archive.svg"),
    ("0018_Artifact", "Artifact", "0018_Artifact.svg"),
    (
        "0019_Assignment_Task",
        "Assignment Task",
        "0019_Assignment_Task.svg"
    ),
    ("0020_Athena", "Athena", "0020_Athena.svg"),
    ("0021_Attribute", "Attribute", "0021_Attribute.svg"),
    ("0022_Attributes", "Attributes", "0022_Attributes.svg"),
    ("0023_Auto_Scaling", "Auto Scaling", "0023_Auto_Scaling.svg"),
    ("0024_Automation", "Automation", "0024_Automation.svg"),
    ("0025_AWS_IoT", "AWS IoT", "0025_AWS_IoT.svg"),
    ("0026_Bank", "Bank", "0026_Bank.svg"),
    ("0027_Batch", "Batch", "0027_Batch.svg"),
    ("0028_Bicycle", "Bicycle", "0028_Bicycle.svg"),
    ("0029_Bucket", "Bucket", "0029_Bucket.svg"),
    (
        "0030_Bucket_With_Objects",
        "Bucket With Objects",
        "0030_Bucket_With_Objects.svg"
    ),
    (
        "0031_Cached_Volume",
        "Cached Volume",
        "0031_Cached_Volume.svg"
    ),
    ("0032_Cache_Node", "Cache Node", "0032_Cache_Node.svg"),
    ("0033_Camera", "Camera", "0033_Camera.svg"),
    ("0034_Car", "Car", "0034_Car.svg"),
    ("0035_Cart", "Cart", "0035_Cart.svg"),
    ("0036_Certificate", "Certificate", "0036_Certificate.svg"),
    (
        "0037_Certificate_Manager",
        "Certificate Manager",
        "0037_Certificate_Manager.svg"
    ),
    (
        "0038_Certificate_Manager_2",
        "Certificate Manager 2",
        "0038_Certificate_Manager_2.svg"
    ),
    ("0039_Change_Set", "Change Set", "0039_Change_Set.svg"),
    ("0040_Checklist", "Checklist", "0040_Checklist.svg"),
    (
        "0041_Checklist_Cost",
        "Checklist Cost",
        "0041_Checklist_Cost.svg"
    ),
    (
        "0042_Checklist_Fault_Tolerance",
        "Checklist Fault Tolerance",
        "0042_Checklist_Fault_Tolerance.svg"
    ),
    (
        "0043_Checklist_Performance",
        "Checklist Performance",
        "0043_Checklist_Performance.svg"
    ),
    (
        "0044_Checklist_Security",
        "Checklist Security",
        "0044_Checklist_Security.svg"
    ),
    ("0045_Chime", "Chime", "0045_Chime.svg"),
    (
        "0046_Classic_Load_Balancer",
        "Classic Load Balancer",
        "0046_Classic_Load_Balancer.svg"
    ),
    ("0047_CLI", "CLI", "0047_CLI.svg"),
    ("0048_Cloud", "Cloud", "0048_Cloud.svg"),
    ("0049_Cloud_2", "Cloud 2", "0049_Cloud_2.svg"),
    (
        "0050_CloudDirectory",
        "CloudDirectory",
        "0050_CloudDirectory.svg"
    ),
    (
        "0051_CloudFormation",
        "CloudFormation",
        "0051_CloudFormation.svg"
    ),
    ("0052_CloudFront", "CloudFront", "0052_CloudFront.svg"),
    ("0053_CloudHSM", "CloudHSM", "0053_CloudHSM.svg"),
    ("0054_CloudSearch", "CloudSearch", "0054_CloudSearch.svg"),
    ("0055_CloudTrail", "CloudTrail", "0055_CloudTrail.svg"),
    ("0056_CloudWatch", "CloudWatch", "0056_CloudWatch.svg"),
    ("0057_CodeBuild", "CodeBuild", "0057_CodeBuild.svg"),
    ("0058_CodeCommit", "CodeCommit", "0058_CodeCommit.svg"),
    ("0059_CodeDeploy", "CodeDeploy", "0059_CodeDeploy.svg"),
    ("0060_CodePipeline", "CodePipeline", "0060_CodePipeline.svg"),
    ("0061_CodeStar", "CodeStar", "0061_CodeStar.svg"),
    ("0062_Coffee_Pot", "Coffee Pot", "0062_Coffee_Pot.svg"),
    ("0063_Cognito", "Cognito", "0063_Cognito.svg"),
    ("0064_Config", "Config", "0064_Config.svg"),
    ("0065_Config_Rule", "Config Rule", "0065_Config_Rule.svg"),
    ("0066_Connect", "Connect", "0066_Connect.svg"),
    (
        "0067_Corporate_Data_Center",
        "Corporate Data Center",
        "0067_Corporate_Data_Center.svg"
    ),
    (
        "0068_Customer_Gateway",
        "Customer Gateway",
        "0068_Customer_Gateway.svg"
    ),
    (
        "0069_Database_Migration_Service",
        "Database Migration Service",
        "0069_Database_Migration_Service.svg"
    ),
    (
        "0070_Database_Migration_Workflow_Job",
        "Database Migration Workflow Job",
        "0070_Database_Migration_Workflow_Job.svg"
    ),
    (
        "0071_Data_Encryption_Key",
        "Data Encryption Key",
        "0071_Data_Encryption_Key.svg"
    ),
    (
        "0072_Data_Pipeline",
        "Data Pipeline",
        "0072_Data_Pipeline.svg"
    ),
    (
        "0073_DB_Accelerator",
        "DB Accelerator",
        "0073_DB_Accelerator.svg"
    ),
    (
        "0074_DB_on_Instance",
        "DB on Instance",
        "0074_DB_on_Instance.svg"
    ),
    ("0075_Decider", "Decider", "0075_Decider.svg"),
    (
        "0076_Dense_Compute_Node",
        "Dense Compute Node",
        "0076_Dense_Compute_Node.svg"
    ),
    (
        "0077_Dense_Storage_Node",
        "Dense Storage Node",
        "0077_Dense_Storage_Node.svg"
    ),
    ("0078_Deployment", "Deployment", "0078_Deployment.svg"),
    ("0079_Deployments", "Deployments", "0079_Deployments.svg"),
    (
        "0080_Desired_State",
        "Desired State",
        "0080_Desired_State.svg"
    ),
    ("0081_Device_Farm", "Device Farm", "0081_Device_Farm.svg"),
    (
        "0082_Directory_Service",
        "Directory Service",
        "0082_Directory_Service.svg"
    ),
    (
        "0083_Direct_Connect",
        "Direct Connect",
        "0083_Direct_Connect.svg"
    ),
    ("0084_Disk", "Disk", "0084_Disk.svg"),
    ("0085_Documents", "Documents", "0085_Documents.svg"),
    ("0086_Door_Lock", "Door Lock", "0086_Door_Lock.svg"),
    (
        "0087_Download_Distribution",
        "Download Distribution",
        "0087_Download_Distribution.svg"
    ),
    ("0088_Dynamo_DB", "Dynamo DB", "0088_Dynamo_DB.svg"),
    ("0089_EC2", "EC2", "0089_EC2.svg"),
    (
        "0090_EC2_Compute_Container",
        "EC2 Compute Container",
        "0090_EC2_Compute_Container.svg"
    ),
    (
        "0091_EC2_Compute_Container_2",
        "EC2 Compute Container 2",
        "0091_EC2_Compute_Container_2.svg"
    ),
    (
        "0092_EC2_Compute_Container_3",
        "EC2 Compute Container 3",
        "0092_EC2_Compute_Container_3.svg"
    ),
    (
        "0093_EC2_Systems_Manager",
        "EC2 Systems Manager",
        "0093_EC2_Systems_Manager.svg"
    ),
    ("0094_Echo", "Echo", "0094_Echo.svg"),
    ("0095_ECR", "ECR", "0095_ECR.svg"),
    ("0096_ECR_Registry", "ECR Registry", "0096_ECR_Registry.svg"),
    ("0097_ECS", "ECS", "0097_ECS.svg"),
    (
        "0098_Edge_Location",
        "Edge Location",
        "0098_Edge_Location.svg"
    ),
    ("0099_EFS", "EFS", "0099_EFS.svg"),
    ("0100_EFS_Share", "EFS Share", "0100_EFS_Share.svg"),
    ("0101_ElastiCache", "ElastiCache", "0101_ElastiCache.svg"),
    (
        "0102_ElasticSearch_Service",
        "ElasticSearch Service",
        "0102_ElasticSearch_Service.svg"
    ),
    (
        "0103_Elastic_Beanstalk",
        "Elastic Beanstalk",
        "0103_Elastic_Beanstalk.svg"
    ),
    ("0104_Elastic_IP", "Elastic IP", "0104_Elastic_IP.svg"),
    (
        "0105_Elastic_Load_Balancing",
        "Elastic Load Balancing",
        "0105_Elastic_Load_Balancing.svg"
    ),
    (
        "0106_Elastic_Network_Adapter",
        "Elastic Network Adapter",
        "0106_Elastic_Network_Adapter.svg"
    ),
    (
        "0107_Elastic_Network_Interface",
        "Elastic Network Interface",
        "0107_Elastic_Network_Interface.svg"
    ),
    (
        "0108_Elastic_Transcoder",
        "Elastic Transcoder",
        "0108_Elastic_Transcoder.svg"
    ),
    (
        "0109_EL_Load_Balancer",
        "EL Load Balancer",
        "0109_EL_Load_Balancer.svg"
    ),
    ("0110_Email", "Email", "0110_Email.svg"),
    (
        "0111_Email_Notification",
        "Email Notification",
        "0111_Email_Notification.svg"
    ),
    ("0112_EMR", "EMR", "0112_EMR.svg"),
    ("0113_EMR_Cluster", "EMR Cluster", "0113_EMR_Cluster.svg"),
    ("0114_EMR_engine", "EMR engine", "0114_EMR_engine.svg"),
    (
        "0115_EMR_engine_MapR_M3",
        "EMR engine MapR M3",
        "0115_EMR_engine_MapR_M3.svg"
    ),
    (
        "0116_EMR_engine_MapR_M5",
        "EMR engine MapR M5",
        "0116_EMR_engine_MapR_M5.svg"
    ),
    (
        "0117_EMR_engine_MapR_M7",
        "EMR engine MapR M7",
        "0117_EMR_engine_MapR_M7.svg"
    ),
    (
        "0118_Encrypted_Data",
        "Encrypted Data",
        "0118_Encrypted_Data.svg"
    ),
    ("0119_Endpoints", "Endpoints", "0119_Endpoints.svg"),
    (
        "0120_Event_Event_Based",
        "Event Event Based",
        "0120_Event_Event_Based.svg"
    ),
    (
        "0121_Event_Time_Based",
        "Event Time Based",
        "0121_Event_Time_Based.svg"
    ),
    ("0122_Factory", "Factory", "0122_Factory.svg"),
    (
        "0123_Filtering_Rule",
        "Filtering Rule",
        "0123_Filtering_Rule.svg"
    ),
    ("0124_Fire_TV", "Fire TV", "0124_Fire_TV.svg"),
    (
        "0125_Fire_TV_Stick",
        "Fire TV Stick",
        "0125_Fire_TV_Stick.svg"
    ),
    ("0126_Flow_Logs", "Flow Logs", "0126_Flow_Logs.svg"),
    ("0127_Forums", "Forums", "0127_Forums.svg"),
    ("0128_GameLift", "GameLift", "0128_GameLift.svg"),
    ("0129_Generic", "Generic", "0129_Generic.svg"),
    (
        "0130_Generic_Database",
        "Generic Database",
        "0130_Generic_Database.svg"
    ),
    ("0131_Glacier", "Glacier", "0131_Glacier.svg"),
    (
        "0132_Global_Secondary_Index",
        "Global Secondary Index",
        "0132_Global_Secondary_Index.svg"
    ),
    ("0133_Glue", "Glue", "0133_Glue.svg"),
    ("0134_Greengrass", "Greengrass", "0134_Greengrass.svg"),
    (
        "0135_Hardware_Board",
        "Hardware Board",
        "0135_Hardware_Board.svg"
    ),
    ("0136_HDFS_Cluster", "HDFS Cluster", "0136_HDFS_Cluster.svg"),
    ("0137_Hosted_Zone", "Hosted Zone", "0137_Hosted_Zone.svg"),
    ("0138_House", "House", "0138_House.svg"),
    (
        "0139_HTTP_2_Protocol",
        "HTTP 2 Protocol",
        "0139_HTTP_2_Protocol.svg"
    ),
    (
        "0140_HTTP_Notification",
        "HTTP Notification",
        "0140_HTTP_Notification.svg"
    ),
    (
        "0141_HTTP_Protocol",
        "HTTP Protocol",
        "0141_HTTP_Protocol.svg"
    ),
    (
        "0142_Human_Intelligence_Tasks_HIT",
        "Human Intelligence Tasks HIT",
        "0142_Human_Intelligence_Tasks_HIT.svg"
    ),
    ("0143_IAM", "IAM", "0143_IAM.svg"),
    (
        "0144_Import_Export",
        "Import Export",
        "0144_Import_Export.svg"
    ),
    ("0145_Inspector", "Inspector", "0145_Inspector.svg"),
    ("0146_Instance", "Instance", "0146_Instance.svg"),
    ("0147_Instances", "Instances", "0147_Instances.svg"),
    ("0148_Instances_2", "Instances 2", "0148_Instances_2.svg"),
    (
        "0149_Instance_with_CloudWatch",
        "Instance with CloudWatch",
        "0149_Instance_with_CloudWatch.svg"
    ),
    ("0150_Internet", "Internet", "0150_Internet.svg"),
    ("0151_Internet_2", "Internet 2", "0151_Internet_2.svg"),
    ("0152_Internet_3", "Internet 3", "0152_Internet_3.svg"),
    (
        "0153_Internet_Gateway",
        "Internet Gateway",
        "0153_Internet_Gateway.svg"
    ),
    ("0154_Inventory", "Inventory", "0154_Inventory.svg"),
    ("0155_iOS", "iOS", "0155_iOS.svg"),
    ("0156_Item", "Item", "0156_Item.svg"),
    ("0157_Items", "Items", "0157_Items.svg"),
    ("0158_Kinesis", "Kinesis", "0158_Kinesis.svg"),
    (
        "0159_Kinesis_Analytics",
        "Kinesis Analytics",
        "0159_Kinesis_Analytics.svg"
    ),
    (
        "0160_Kinesis_enabled_app",
        "Kinesis enabled app",
        "0160_Kinesis_enabled_app.svg"
    ),
    (
        "0161_Kinesis_Firehose",
        "Kinesis Firehose",
        "0161_Kinesis_Firehose.svg"
    ),
    (
        "0162_Kinesis_Streams",
        "Kinesis Streams",
        "0162_Kinesis_Streams.svg"
    ),
    ("0163_KMS", "KMS", "0163_KMS.svg"),
    ("0164_Lambda", "Lambda", "0164_Lambda.svg"),
    (
        "0165_Lambda_Function",
        "Lambda Function",
        "0165_Lambda_Function.svg"
    ),
    (
        "0166_Lambda_Function_2",
        "Lambda Function 2",
        "0166_Lambda_Function_2.svg"
    ),
    ("0167_Layers", "Layers", "0167_Layers.svg"),
    ("0168_Lex", "Lex", "0168_Lex.svg"),
    ("0169_Lightbulb", "Lightbulb", "0169_Lightbulb.svg"),
    ("0170_Lightsail", "Lightsail", "0170_Lightsail.svg"),
    (
        "0171_Long_Term_Security_Credential",
        "Long Term Security Credential",
        "0171_Long_Term_Security_Credential.svg"
    ),
    (
        "0172_Machine_Learning",
        "Machine Learning",
        "0172_Machine_Learning.svg"
    ),
    ("0173_Macie", "Macie", "0173_Macie.svg"),
    (
        "0174_Maintenance_Window",
        "Maintenance Window",
        "0174_Maintenance_Window.svg"
    ),
    (
        "0175_Managed_Services",
        "Managed Services",
        "0175_Managed_Services.svg"
    ),
    (
        "0176_Management_Console",
        "Management Console",
        "0176_Management_Console.svg"
    ),
    (
        "0177_Mechanical_Turk",
        "Mechanical Turk",
        "0177_Mechanical_Turk.svg"
    ),
    (
        "0178_Medical_Emergency",
        "Medical Emergency",
        "0178_Medical_Emergency.svg"
    ),
    ("0179_Memcached", "Memcached", "0179_Memcached.svg"),
    ("0180_Message", "Message", "0180_Message.svg"),
    ("0181_MFA_Token", "MFA Token", "0181_MFA_Token.svg"),
    (
        "0182_Migration_Hub",
        "Migration Hub",
        "0182_Migration_Hub.svg"
    ),
    (
        "0183_Migration_Hub_2",
        "Migration Hub 2",
        "0183_Migration_Hub_2.svg"
    ),
    (
        "0184_Mobile_Analytics",
        "Mobile Analytics",
        "0184_Mobile_Analytics.svg"
    ),
    (
        "0185_Mobile_Client",
        "Mobile Client",
        "0185_Mobile_Client.svg"
    ),
    ("0186_Mobile_Hub", "Mobile Hub", "0186_Mobile_Hub.svg"),
    ("0187_Monitoring", "Monitoring", "0187_Monitoring.svg"),
    (
        "0188_MQTT_Protocol",
        "MQTT Protocol",
        "0188_MQTT_Protocol.svg"
    ),
    (
        "0189_MS_SQL_Instance",
        "MS SQL Instance",
        "0189_MS_SQL_Instance.svg"
    ),
    (
        "0190_MS_SQL_Instance_2",
        "MS SQL Instance 2",
        "0190_MS_SQL_Instance_2.svg"
    ),
    ("0191_Multimedia", "Multimedia", "0191_Multimedia.svg"),
    (
        "0192_MySQL_DB_Instance",
        "MySQL DB Instance",
        "0192_MySQL_DB_Instance.svg"
    ),
    (
        "0193_MySQL_DB_Instance_2",
        "MySQL DB Instance 2",
        "0193_MySQL_DB_Instance_2.svg"
    ),
    (
        "0194_Network_Access_Controllist",
        "Network Access Controllist",
        "0194_Network_Access_Controllist.svg"
    ),
    (
        "0195_Non_Cached_Volume",
        "Non Cached Volume",
        "0195_Non_Cached_Volume.svg"
    ),
    ("0196_Object", "Object", "0196_Object.svg"),
    (
        "0197_Office_Building",
        "Office Building",
        "0197_Office_Building.svg"
    ),
    ("0198_OpsWorks", "OpsWorks", "0198_OpsWorks.svg"),
    (
        "0199_Optimized_Instance",
        "Optimized Instance",
        "0199_Optimized_Instance.svg"
    ),
    (
        "0200_Oracle_DB_Instance",
        "Oracle DB Instance",
        "0200_Oracle_DB_Instance.svg"
    ),
    (
        "0201_Oracle_DB_Instance_2",
        "Oracle DB Instance 2",
        "0201_Oracle_DB_Instance_2.svg"
    ),
    (
        "0202_Organizations",
        "Organizations",
        "0202_Organizations.svg"
    ),
    (
        "0203_Parameter_Store",
        "Parameter Store",
        "0203_Parameter_Store.svg"
    ),
    (
        "0204_Patch_Manager",
        "Patch Manager",
        "0204_Patch_Manager.svg"
    ),
    ("0205_Permissions", "Permissions", "0205_Permissions.svg"),
    (
        "0206_Permissions_2",
        "Permissions 2",
        "0206_Permissions_2.svg"
    ),
    ("0207_Pinpoint", "Pinpoint", "0207_Pinpoint.svg"),
    ("0208_PIOP", "PIOP", "0208_PIOP.svg"),
    (
        "0209_Police_Emergency",
        "Police Emergency",
        "0209_Police_Emergency.svg"
    ),
    ("0210_Policy", "Policy", "0210_Policy.svg"),
    ("0211_Polly", "Polly", "0211_Polly.svg"),
    (
        "0212_Postgre_SQL_Instance",
        "Postgre SQL Instance",
        "0212_Postgre_SQL_Instance.svg"
    ),
    ("0213_Queue", "Queue", "0213_Queue.svg"),
    ("0214_QuickSight", "QuickSight", "0214_QuickSight.svg"),
    ("0215_RDS", "RDS", "0215_RDS.svg"),
    (
        "0216_RDS_DB_Instance",
        "RDS DB Instance",
        "0216_RDS_DB_Instance.svg"
    ),
    (
        "0217_RDS_DB_Instance_Read_Replica",
        "RDS DB Instance Read Replica",
        "0217_RDS_DB_Instance_Read_Replica.svg"
    ),
    (
        "0218_RDS_DB_Instance_standby_multi_AZ",
        "RDS DB Instance standby multi AZ",
        "0218_RDS_DB_Instance_standby_multi_AZ.svg"
    ),
    ("0219_Redis", "Redis", "0219_Redis.svg"),
    ("0220_Redshift", "Redshift", "0220_Redshift.svg"),
    ("0221_Rekognition", "Rekognition", "0221_Rekognition.svg"),
    (
        "0222_Reported_State",
        "Reported State",
        "0222_Reported_State.svg"
    ),
    ("0223_Requester", "Requester", "0223_Requester.svg"),
    ("0224_Rescue", "Rescue", "0224_Rescue.svg"),
    ("0225_Resources", "Resources", "0225_Resources.svg"),
    ("0226_Role", "Role", "0226_Role.svg"),
    ("0227_Router", "Router", "0227_Router.svg"),
    ("0228_Route_53", "Route 53", "0228_Route_53.svg"),
    ("0229_Route_Table", "Route Table", "0229_Route_Table.svg"),
    ("0230_Rule", "Rule", "0230_Rule.svg"),
    ("0231_Run_Command", "Run Command", "0231_Run_Command.svg"),
    ("0232_S3", "S3", "0232_S3.svg"),
    ("0233_SAML_Token", "SAML Token", "0233_SAML_Token.svg"),
    (
        "0234_Search_Documents",
        "Search Documents",
        "0234_Search_Documents.svg"
    ),
    ("0235_Sensor", "Sensor", "0235_Sensor.svg"),
    (
        "0236_Server_Migration_Service",
        "Server Migration Service",
        "0236_Server_Migration_Service.svg"
    ),
    (
        "0237_Service_Catalog",
        "Service Catalog",
        "0237_Service_Catalog.svg"
    ),
    ("0238_Servo", "Servo", "0238_Servo.svg"),
    ("0239_SES", "SES", "0239_SES.svg"),
    ("0240_Shadow", "Shadow", "0240_Shadow.svg"),
    ("0241_Shield", "Shield", "0241_Shield.svg"),
    ("0242_Simulator", "Simulator", "0242_Simulator.svg"),
    ("0243_Snapshot", "Snapshot", "0243_Snapshot.svg"),
    ("0244_Snowball", "Snowball", "0244_Snowball.svg"),
    ("0245_SNS", "SNS", "0245_SNS.svg"),
    (
        "0246_Spot_Instance",
        "Spot Instance",
        "0246_Spot_Instance.svg"
    ),
    ("0247_SQL_Master", "SQL Master", "0247_SQL_Master.svg"),
    ("0248_SQL_Slave", "SQL Slave", "0248_SQL_Slave.svg"),
    ("0249_SQS", "SQS", "0249_SQS.svg"),
    ("0250_SSL_Padlock", "SSL Padlock", "0250_SSL_Padlock.svg"),
    (
        "0251_Stack_AWS_CloudFormation",
        "Stack AWS CloudFormation",
        "0251_Stack_AWS_CloudFormation.svg"
    ),
    (
        "0252_Stack_AWS_OpsWorks",
        "Stack AWS OpsWorks",
        "0252_Stack_AWS_OpsWorks.svg"
    ),
    (
        "0253_State_Manager",
        "State Manager",
        "0253_State_Manager.svg"
    ),
    (
        "0254_Step_Functions",
        "Step Functions",
        "0254_Step_Functions.svg"
    ),
    (
        "0255_Storage_Gateway",
        "Storage Gateway",
        "0255_Storage_Gateway.svg"
    ),
    (
        "0256_Streaming_Distribution",
        "Streaming Distribution",
        "0256_Streaming_Distribution.svg"
    ),
    ("0257_STS", "STS", "0257_STS.svg"),
    ("0258_STS_2", "STS 2", "0258_STS_2.svg"),
    ("0259_SWF", "SWF", "0259_SWF.svg"),
    ("0260_Table", "Table", "0260_Table.svg"),
    ("0261_Tape_Storage", "Tape Storage", "0261_Tape_Storage.svg"),
    ("0262_Template", "Template", "0262_Template.svg"),
    (
        "0263_Temporary_Security_Credential",
        "Temporary Security Credential",
        "0263_Temporary_Security_Credential.svg"
    ),
    ("0264_Thermostat", "Thermostat", "0264_Thermostat.svg"),
    (
        "0265_Toolkit_for_Eclipse",
        "Toolkit for Eclipse",
        "0265_Toolkit_for_Eclipse.svg"
    ),
    (
        "0266_Toolkit_for_Visual_Studio",
        "Toolkit for Visual Studio",
        "0266_Toolkit_for_Visual_Studio.svg"
    ),
    (
        "0267_Toolkit_for_Windows_PowerShell",
        "Toolkit for Windows PowerShell",
        "0267_Toolkit_for_Windows_PowerShell.svg"
    ),
    ("0268_Topic", "Topic", "0268_Topic.svg"),
    ("0269_Topic_2", "Topic 2", "0269_Topic_2.svg"),
    (
        "0270_Traditional_Server",
        "Traditional Server",
        "0270_Traditional_Server.svg"
    ),
    ("0271_Travel", "Travel", "0271_Travel.svg"),
    (
        "0272_Trusted_Advisor",
        "Trusted Advisor",
        "0272_Trusted_Advisor.svg"
    ),
    ("0273_User", "User", "0273_User.svg"),
    ("0274_Users", "Users", "0274_Users.svg"),
    ("0275_Utility", "Utility", "0275_Utility.svg"),
    ("0276_Vault", "Vault", "0276_Vault.svg"),
    (
        "0277_Virtual_Private_Cloud",
        "Virtual Private Cloud",
        "0277_Virtual_Private_Cloud.svg"
    ),
    (
        "0278_Virtual_Tape_Library",
        "Virtual Tape Library",
        "0278_Virtual_Tape_Library.svg"
    ),
    ("0279_Volume", "Volume", "0279_Volume.svg"),
    ("0280_VPC", "VPC", "0280_VPC.svg"),
    (
        "0281_VPC_NAT_Gateway",
        "VPC NAT Gateway",
        "0281_VPC_NAT_Gateway.svg"
    ),
    ("0282_VPC_Peering", "VPC Peering", "0282_VPC_Peering.svg"),
    (
        "0283_VPN_Connection",
        "VPN Connection",
        "0283_VPN_Connection.svg"
    ),
    ("0284_VPN_Gateway", "VPN Gateway", "0284_VPN_Gateway.svg"),
    ("0285_WAF", "WAF", "0285_WAF.svg"),
    ("0286_Windfarm", "Windfarm", "0286_Windfarm.svg"),
    ("0287_WorkDocs", "WorkDocs", "0287_WorkDocs.svg"),
    ("0288_Worker", "Worker", "0288_Worker.svg"),
    ("0289_WorkMail", "WorkMail", "0289_WorkMail.svg"),
    ("0290_WorkSpaces", "WorkSpaces", "0290_WorkSpaces.svg"),
    ("0291_X1_Instance", "X1 Instance", "0291_X1_Instance.svg"),
    ("0292_X_Ray", "X Ray", "0292_X_Ray.svg"),
);

/// 按 token 取英文显示名。
pub fn aws3_label(name: &str) -> Option<&'static str> {
    AWS3.iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, label, _)| *label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_293_aws3_embedded() {
        assert_eq!(AWS3.len(), 293);
        for (name, label, _) in AWS3 {
            assert!(aws3_svg_bytes(name).is_some(), "缺少嵌入的 SVG: {name}");
            assert_eq!(aws3_label(name), Some(*label));
        }
        assert!(aws3_svg_bytes("no-such-icon").is_none());
    }
}
