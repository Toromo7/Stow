import {
  Controller,
  Get,
  Param,
  Query,
  Request,
  UseGuards,
} from '@nestjs/common';
import {
  ApiTags,
  ApiOperation,
  ApiResponse,
  ApiBearerAuth,
  ApiParam,
  ApiQuery,
} from '@nestjs/swagger';
import { JwtAuthGuard } from '../common/guards/jwt-auth.guard';
import { TierInterestRateService } from './services/tier-interest-rate.service';
import {
  TierInterestRateDto,
  UserTierDto,
  TierAdjustedRateDto,
  TierBenefitsComparisonDto,
} from './dto/tier-interest-rate-response.dto';
import { TierInterestRateHistory } from './entities/tier-interest-rate-history.entity';

/**
 * Public endpoints for tier interest rates.
 * Users can view available tiers, their current tier, and tier benefits.
 */
@ApiTags('Tier Interest Rates')
@Controller('tier-interest-rates')
@UseGuards(JwtAuthGuard)
@ApiBearerAuth()
export class TierInterestRatesController {
  constructor(
    private readonly tierInterestRateService: TierInterestRateService,
  ) {}

  @Get('tiers')
  @ApiOperation({
    summary: 'List all available interest rate tiers',
    description: 'Get all active tier configurations showing balance requirements and benefits',
  })
  @ApiResponse({
    status: 200,
    description: 'List of available tiers',
    type: [TierInterestRateDto],
  })
  @ApiQuery({
    name: 'active_only',
    required: false,
    type: Boolean,
    description: 'Filter to only active tiers',
  })
  async listTiers(
    @Query('active_only') activeOnly?: string,
  ): Promise<TierInterestRateDto[]> {
    const isActiveOnly = activeOnly === 'true';
    const tiers = await this.tierInterestRateService.listTiers(isActiveOnly);
    return tiers.map((tier) => ({
      id: tier.id,
      tier_name: tier.tier_name,
      description: tier.description,
      min_balance: tier.min_balance,
      max_balance: tier.max_balance,
      bonus_apy: tier.bonus_apy,
      rate_multiplier: tier.rate_multiplier,
      tier_priority: tier.tier_priority,
      is_active: tier.is_active,
      badge_color: tier.badge_color,
      badge_icon: tier.badge_icon,
      notes: tier.notes,
      created_at: tier.created_at,
      updated_at: tier.updated_at,
    }));
  }

  @Get('tiers/:tierId')
  @ApiOperation({
    summary: 'Get details of a specific tier',
    description: 'Get detailed information about a specific interest rate tier',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier details',
    type: TierInterestRateDto,
  })
  @ApiResponse({ status: 404, description: 'Tier not found' })
  @ApiParam({ name: 'tierId', description: 'Tier ID' })
  async getTier(@Param('tierId') tierId: string): Promise<TierInterestRateDto> {
    const tier = await this.tierInterestRateService.getTier(tierId);
    return {
      id: tier.id,
      tier_name: tier.tier_name,
      description: tier.description,
      min_balance: tier.min_balance,
      max_balance: tier.max_balance,
      bonus_apy: tier.bonus_apy,
      rate_multiplier: tier.rate_multiplier,
      tier_priority: tier.tier_priority,
      is_active: tier.is_active,
      badge_color: tier.badge_color,
      badge_icon: tier.badge_icon,
      notes: tier.notes,
      created_at: tier.created_at,
      updated_at: tier.updated_at,
    };
  }

  @Get('my-tier')
  @ApiOperation({
    summary: 'Get my current tier information',
    description: 'Get authenticated user\'s current tier, benefits, and progress to next tier',
  })
  @ApiResponse({
    status: 200,
    description: 'User tier information',
    type: UserTierDto,
  })
  async getMyTier(@Request() req): Promise<UserTierDto> {
    const userAddress = req.user.stellar_address;
    return this.tierInterestRateService.getUserTier(userAddress);
  }

  @Get('my-tier/adjusted-rate')
  @ApiOperation({
    summary: 'Get my tier-adjusted interest rate',
    description: 'Calculate effective interest rate with tier bonuses applied',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier-adjusted rate calculation',
    type: TierAdjustedRateDto,
  })
  @ApiQuery({
    name: 'base_apy',
    required: false,
    type: Number,
    description: 'Base APY to calculate from (defaults to current system rate)',
  })
  async getMyAdjustedRate(
    @Request() req,
    @Query('base_apy') baseApy?: string,
  ): Promise<TierAdjustedRateDto> {
    const userAddress = req.user.stellar_address;
    const baseApyValue = baseApy || '5.0'; // Default base rate
    return this.tierInterestRateService.calculateTierAdjustedRate(
      userAddress,
      baseApyValue,
    );
  }

  @Get('my-tier/benefits-comparison')
  @ApiOperation({
    summary: 'Compare tier benefits',
    description: 'See how different tiers would affect your interest rate',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier benefits comparison',
    type: TierBenefitsComparisonDto,
  })
  @ApiQuery({
    name: 'base_apy',
    required: false,
    type: Number,
    description: 'Base APY for comparison calculations',
  })
  async getMyBenefitsComparison(
    @Request() req,
    @Query('base_apy') baseApy?: string,
  ): Promise<TierBenefitsComparisonDto> {
    const userAddress = req.user.stellar_address;
    const baseApyValue = baseApy ? Number(baseApy) : 5.0;
    return this.tierInterestRateService.getTierBenefitsComparison(
      userAddress,
      baseApyValue,
    );
  }

  @Get('my-tier/history')
  @ApiOperation({
    summary: 'Get my tier history',
    description: 'View history of tier changes and rate calculations',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier history entries',
    type: [TierInterestRateHistory],
  })
  @ApiQuery({
    name: 'limit',
    required: false,
    type: Number,
    description: 'Maximum number of history entries to return',
  })
  async getMyTierHistory(
    @Request() req,
    @Query('limit') limit?: string,
  ): Promise<TierInterestRateHistory[]> {
    const userAddress = req.user.stellar_address;
    const limitValue = limit ? parseInt(limit, 10) : 50;
    return this.tierInterestRateService.getUserTierHistory(
      userAddress,
      limitValue,
    );
  }
}
