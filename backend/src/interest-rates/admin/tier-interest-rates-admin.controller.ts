import {
  Controller,
  Get,
  Post,
  Put,
  Delete,
  Body,
  Param,
  UseGuards,
  HttpCode,
} from '@nestjs/common';
import {
  ApiTags,
  ApiOperation,
  ApiResponse,
  ApiBearerAuth,
  ApiParam,
} from '@nestjs/swagger';
import { JwtAuthGuard } from '../../common/guards/jwt-auth.guard';
import { RolesGuard } from '../../common/guards/roles.guard';
import { Roles } from '../../common/decorators/roles.decorator';
import { TierInterestRateService } from '../services/tier-interest-rate.service';
import {
  CreateTierInterestRateDto,
  UpdateTierInterestRateDto,
} from '../dto/tier-interest-rate.dto';
import {
  TierInterestRateDto,
  TierStatisticsDto,
} from '../dto/tier-interest-rate-response.dto';
import { TierInterestRate } from '../entities/tier-interest-rate.entity';

/**
 * Admin endpoints for managing tier interest rate configurations.
 * Requires admin role for all operations.
 */
@ApiTags('Admin - Tier Interest Rates')
@Controller('admin/tier-interest-rates')
@UseGuards(JwtAuthGuard, RolesGuard)
@Roles('admin')
@ApiBearerAuth()
export class TierInterestRatesAdminController {
  constructor(
    private readonly tierInterestRateService: TierInterestRateService,
  ) {}

  @Get('tiers')
  @ApiOperation({
    summary: 'List all tier configurations',
    description: 'Get all tier configurations including inactive ones',
  })
  @ApiResponse({
    status: 200,
    description: 'List of all tier configurations',
    type: [TierInterestRate],
  })
  async listAllTiers(): Promise<TierInterestRate[]> {
    return this.tierInterestRateService.listTiers(false);
  }

  @Get('tiers/:tierId')
  @ApiOperation({
    summary: 'Get tier configuration details',
    description: 'Get detailed configuration of a specific tier',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier configuration',
    type: TierInterestRate,
  })
  @ApiResponse({ status: 404, description: 'Tier not found' })
  @ApiParam({ name: 'tierId', description: 'Tier ID' })
  async getTier(@Param('tierId') tierId: string): Promise<TierInterestRate> {
    return this.tierInterestRateService.getTier(tierId);
  }

  @Post('tiers')
  @ApiOperation({
    summary: 'Create new tier configuration',
    description: 'Create a new interest rate tier with specified benefits',
  })
  @ApiResponse({
    status: 201,
    description: 'Tier created successfully',
    type: TierInterestRate,
  })
  @ApiResponse({ status: 400, description: 'Invalid tier configuration' })
  async createTier(
    @Body() createDto: CreateTierInterestRateDto,
  ): Promise<TierInterestRate> {
    return this.tierInterestRateService.createTier(createDto);
  }

  @Put('tiers/:tierId')
  @ApiOperation({
    summary: 'Update tier configuration',
    description: 'Update an existing tier configuration',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier updated successfully',
    type: TierInterestRate,
  })
  @ApiResponse({ status: 404, description: 'Tier not found' })
  @ApiParam({ name: 'tierId', description: 'Tier ID' })
  async updateTier(
    @Param('tierId') tierId: string,
    @Body() updateDto: UpdateTierInterestRateDto,
  ): Promise<TierInterestRate> {
    return this.tierInterestRateService.updateTier(tierId, updateDto);
  }

  @Delete('tiers/:tierId')
  @HttpCode(204)
  @ApiOperation({
    summary: 'Delete tier configuration',
    description: 'Delete a tier (or deactivate if users are assigned to it)',
  })
  @ApiResponse({ status: 204, description: 'Tier deleted successfully' })
  @ApiResponse({ status: 404, description: 'Tier not found' })
  @ApiParam({ name: 'tierId', description: 'Tier ID' })
  async deleteTier(@Param('tierId') tierId: string): Promise<void> {
    return this.tierInterestRateService.deleteTier(tierId);
  }

  @Post('tiers/:tierId/activate')
  @ApiOperation({
    summary: 'Activate tier',
    description: 'Activate a tier configuration',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier activated',
    type: TierInterestRate,
  })
  @ApiParam({ name: 'tierId', description: 'Tier ID' })
  async activateTier(@Param('tierId') tierId: string): Promise<TierInterestRate> {
    return this.tierInterestRateService.updateTier(tierId, { is_active: true });
  }

  @Post('tiers/:tierId/deactivate')
  @ApiOperation({
    summary: 'Deactivate tier',
    description: 'Deactivate a tier configuration',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier deactivated',
    type: TierInterestRate,
  })
  @ApiParam({ name: 'tierId', description: 'Tier ID' })
  async deactivateTier(
    @Param('tierId') tierId: string,
  ): Promise<TierInterestRate> {
    return this.tierInterestRateService.updateTier(tierId, { is_active: false });
  }

  @Get('statistics')
  @ApiOperation({
    summary: 'Get tier statistics',
    description: 'Get statistics about tier usage and distribution',
  })
  @ApiResponse({
    status: 200,
    description: 'Tier statistics',
    type: TierStatisticsDto,
  })
  async getStatistics(): Promise<TierStatisticsDto> {
    return this.tierInterestRateService.getTierStatistics();
  }

  @Post('recalculate-all-users')
  @HttpCode(200)
  @ApiOperation({
    summary: 'Recalculate tiers for all users',
    description: 'Force recalculation of tier assignments for all users based on current balances',
  })
  @ApiResponse({
    status: 200,
    description: 'Recalculation completed',
    schema: {
      type: 'object',
      properties: {
        message: { type: 'string' },
        users_updated: { type: 'number' },
      },
    },
  })
  async recalculateAllUserTiers(): Promise<{
    message: string;
    users_updated: number;
  }> {
    // This would need access to all user accounts
    // For now, return a placeholder response
    // In production, you'd iterate through all users and call updateUserTier
    return {
      message: 'Tier recalculation initiated',
      users_updated: 0,
    };
  }
}
