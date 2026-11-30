# Запускать в PowerShell ОТ ИМЕНИ АДМИНИСТРАТОРА.
# Останавливает и отключает (Disabled) все службы ASUS / Armoury Crate / Aura Sync.

$ErrorActionPreference = 'Continue'

$services = @(
    'LightingService',
    'ArmouryCrateService',
    'ArmouryCrateDownloadTool',
    'ROG Live Service',
    'asComSvc',
    'AsusCertService',
    'AsusUpdateCheck',
    'AsusROGLSLService',
    'asus',
    'asusm',
    'AsusFanControlService',
    'SONiXDDRService'
)

foreach ($name in $services) {
    $svc = Get-Service -Name $name -ErrorAction SilentlyContinue
    if ($null -ne $svc) {
        Write-Host "Отключаю службу: $name (была: $($svc.Status), $($svc.StartType))" -ForegroundColor Cyan
        if ($svc.Status -ne 'Stopped') {
            Stop-Service -Name $name -Force -ErrorAction SilentlyContinue
        }
        Set-Service -Name $name -StartupType Disabled -ErrorAction SilentlyContinue
    }
}

$procs = @(
    'ArmouryCrate',
    'ArmouryCrate.Service',
    'ArmouryCrate.UserSessionHelper',
    'ArmourySocketServer',
    'ArmourySwAgent',
    'asus_framework',
    'LightingService',
    'ROGLiveService',
    'AsusCertService',
    'AsusUpdateCheck',
    'AsusFanControlService',
    'SONiXDDRService_x64'
)

foreach ($p in $procs) {
    Get-Process -Name $p -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}

# Отключить автозадачу планировщика ASUS / Armoury Crate, если есть
Get-ScheduledTask | Where-Object { $_.TaskName -match 'ASUS|Armoury|P508|AcPower' -or $_.TaskPath -match 'ASUS' } | ForEach-Object {
    Write-Host "Отключаю задачу планировщика: $($_.TaskPath)$($_.TaskName)" -ForegroundColor Yellow
    Disable-ScheduledTask -TaskName $_.TaskName -TaskPath $_.TaskPath -ErrorAction SilentlyContinue | Out-Null
}

Write-Host "`nИтоговый статус служб:" -ForegroundColor Green
Get-Service | Where-Object { $_.Name -match 'Asus|Aura|Armoury|Lighting|ROG|SONiX' } | Select-Object Name, Status, StartType | Format-Table -AutoSize
