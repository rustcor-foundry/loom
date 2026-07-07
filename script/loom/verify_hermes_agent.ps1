param(
    [string]$Endpoint = "http://localhost:8642/v1",
    [string]$ApiKey = "",
    [string]$Model = "hermes-agent",
    [string]$Prompt = "Reply with hermes-ok only."
)

$ErrorActionPreference = "Stop"

function Normalize-OpenAIBaseUrl {
    param([string]$Value)

    $trimmed = $Value.Trim().TrimEnd("/")
    if ([string]::IsNullOrWhiteSpace($trimmed)) {
        return "http://localhost:8642/v1"
    }

    if ($trimmed -notmatch "^https?://") {
        $trimmed = "http://$trimmed"
    }

    $uri = [Uri]$trimmed
    if ([string]::IsNullOrWhiteSpace($uri.AbsolutePath) -or $uri.AbsolutePath -eq "/") {
        return "$trimmed/v1"
    }

    return $trimmed
}

$baseUrl = Normalize-OpenAIBaseUrl $Endpoint
$headers = @{}
if (-not [string]::IsNullOrWhiteSpace($ApiKey)) {
    $headers.Authorization = "Bearer $ApiKey"
}

Write-Host "Checking Hermes Agent models at $baseUrl/models"
$models = Invoke-RestMethod -Uri "$baseUrl/models" -Headers $headers
$modelIds = @($models.data | ForEach-Object { $_.id })
if ($modelIds.Count -eq 0) {
    throw "Hermes Agent is reachable, but /models did not advertise any models."
}
Write-Host "Models: $($modelIds -join ', ')"

if ($Model -eq "hermes-agent" -and ($modelIds -notcontains $Model)) {
    $Model = $modelIds[0]
    Write-Host "Using advertised model: $Model"
}

$body = @{
    model = $Model
    messages = @(
        @{
            role = "user"
            content = $Prompt
        }
    )
    stream = $false
} | ConvertTo-Json -Depth 5

Write-Host "Checking Hermes Agent chat completion with model $Model"
$completion = Invoke-RestMethod `
    -Method Post `
    -Uri "$baseUrl/chat/completions" `
    -Headers $headers `
    -ContentType "application/json" `
    -Body $body

$content = $completion.choices[0].message.content
if ([string]::IsNullOrWhiteSpace($content)) {
    throw "Hermes Agent returned an empty chat completion."
}

Write-Host "Hermes Agent response:"
Write-Host $content
